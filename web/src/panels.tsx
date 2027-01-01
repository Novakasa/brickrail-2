import { ChevronDown, ChevronRight, PanelLeft, PanelRight, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";
import {
  BAR_GROUPS,
  offered,
  promptOf,
  promptText,
  refusalText,
  shownAs,
  type Offered,
} from "./actions";
import {
  same,
  subjectKind,
  type Interaction,
  type SubjectKind,
} from "./interaction";
import type { Session } from "./session";
import {
  asks,
  fieldLabel,
  kindWords,
  labelText,
  markText,
  referencesTo,
  statusLabel,
  statusWords,
  titleOf,
  titleText,
} from "./subjects";
import { NO_TEXT, t, verbatim, type Text } from "./text";
import type {
  Action,
  ChoiceOption,
  FieldAddress,
  FieldAnswer,
  FieldChoice,
  FieldView,
  Hint,
  LayoutCommand,
  Listing,
  Mark,
  Notice,
  Related,
  Relation,
  Request,
  Result,
  RowAction,
  RowView,
  StatusPart,
  StatusSlot,
  Subject,
} from "./types";

type Props = { session: Session; interaction: Interaction };

/** So many of a kind of subject. */
const count = (n: number, kind: SubjectKind) =>
  t("count", n, kindWords[kind].name, kindWords[kind].plural);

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
  if ("StrategyFailed" in notice) {
    return t("notice.strategyFailed", titleOf({ Train: notice.StrategyFailed.train }, session));
  }
  if ("TrainPositionUnverified" in notice) {
    const { train } = notice.TrainPositionUnverified;
    return t("notice.positionUnverified", titleOf({ Train: train }, session));
  }
  const { cause } = notice.EmergencyStop;
  if (cause === "HardwareLost") return t("notice.stopped.hardwareLost");
  if ("UnaccountedMarkerHit" in cause) {
    const { train } = cause.UnaccountedMarkerHit;
    return t("notice.stopped.unaccountedMarkerHit", titleOf({ Train: train }, session));
  }
  const { train, fault } = cause.TrainFaulted;
  return t(`notice.stopped.fault.${fault}`, titleOf({ Train: train }, session));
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
      className={[Icon && "icon", offer.urgent && "urgent"].filter(Boolean).join(" ") || undefined}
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

/**
 * An action of the selection as the inspector lists it, one to a line: the
 * symbol a row of the inventory shows for it, its label, and the keys that
 * run it.
 */
function ActionLine({ offer, interaction }: { offer: Offered; interaction: Interaction }) {
  const Glyph = offer.glyph ?? offer.icon;
  return (
    <button
      className="line"
      disabled={offer.reason !== null}
      {...says(undefined, undefined, offer.reason)}
      aria-pressed={offer.pressed}
      aria-busy={offer.underWay}
      onPointerEnter={() => interaction.pointAtAction(offer.action)}
      onPointerLeave={() => interaction.pointAtAction(null)}
      onClick={() => interaction.run(offer.action)}
    >
      <span className="glyph">{Glyph && <Glyph size={14} aria-hidden />}</span>
      <span className="label">{offer.label}</span>
      {offer.shortcut && <Keys shortcut={offer.shortcut} />}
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

/** What a field is called, or no text where its place says it. */
const labelOf = (field: FieldView): Text =>
  field.label === null ? NO_TEXT : labelText(field.label);

/**
 * Commits an answer at a field address: asks the core for its command and
 * sends it. Answers why it was not committed, or `null`.
 */
function answer(props: Props, address: FieldAddress, given: FieldAnswer): Text | null {
  return commit(props, props.interaction.fieldCommand(address, given));
}

/**
 * A button for an answer at a field address that needs nothing more from
 * the user, where the address takes it.
 */
function AnswerButton({
  address,
  given,
  label,
  title,
  ...props
}: Props & { address: FieldAddress; given: FieldAnswer; label: Text; title: Text }) {
  const command = props.interaction.fieldCommand(address, given);
  return command && <CommandButton {...props} command={command} label={label} title={title} />;
}

function TextField({ field, held, ...props }: Props & { field: FieldView; held: string }) {
  const [value, setValue] = useState(held);
  const [problem, setProblem] = useState<Text | null>(null);
  const done = () => {
    if (value === held) return setProblem(null);
    setProblem(answer(props, field.address, { Text: value }));
  };
  return (
    <>
      <input
        value={value}
        aria-label={labelOf(field)}
        aria-invalid={problem !== null}
        onChange={(event) => setValue(event.target.value)}
        onBlur={done}
        onKeyDown={(event) => {
          if (event.key === "Enter") done();
          if (event.key === "Escape") {
            setValue(held);
            setProblem(null);
          }
        }}
      />
      {problem !== null && <span className="problem">{problem}</span>}
    </>
  );
}

/**
 * A whole number with bounds: a slider beside the text it can also be typed
 * into, on one line. Sliding shows the number as it goes and commits it
 * when the slider is let go.
 */
function BoundedNumberField({
  field,
  held,
  most,
  ...props
}: Props & { field: FieldView; held: string; most: number }) {
  const [value, setValue] = useState(held);
  const [problem, setProblem] = useState<Text | null>(null);
  const commit = (typed: string) => {
    if (typed === held) return setProblem(null);
    setProblem(answer(props, field.address, { Text: typed }));
  };
  const slid = Number(value);
  return (
    <>
      <div className="bounded">
        <input
          type="range"
          min={0}
          max={most}
          value={Number.isFinite(slid) ? slid : 0}
          aria-label={labelOf(field)}
          onChange={(event) => setValue(event.target.value)}
          onPointerUp={(event) => commit(event.currentTarget.value)}
          onBlur={(event) => commit(event.currentTarget.value)}
        />
        <input
          value={value}
          inputMode="numeric"
          aria-label={labelOf(field)}
          aria-invalid={problem !== null}
          onChange={(event) => setValue(event.target.value)}
          onBlur={() => commit(value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") commit(value);
            if (event.key === "Escape") {
              setValue(held);
              setProblem(null);
            }
          }}
        />
      </div>
      {problem !== null && <span className="problem">{problem}</span>}
    </>
  );
}

/**
 * A choice: its options, each disabled with the reason where it cannot be
 * had as things stand. With none chosen yet the choice still to make shows
 * in their place.
 */
function ChoiceField({
  field,
  chosen,
  options,
  ...props
}: Props & { field: FieldView; chosen: FieldChoice | null; options: ChoiceOption[] }) {
  const [problem, setProblem] = useState<Text | null>(null);
  const key = chosen === null ? null : JSON.stringify(chosen);
  const at = options.findIndex((option) => JSON.stringify(option.choice) === key);
  return (
    <>
      <select
        value={at < 0 ? "" : at}
        aria-label={labelOf(field)}
        onChange={(event) => {
          const { choice } = options[Number(event.target.value)];
          setProblem(answer(props, field.address, { Choose: choice }));
        }}
      >
        {at < 0 && (
          <option value="" disabled>
            {t("field.reference.choose")}
          </option>
        )}
        {options.map(({ label, refusal }, option) => {
          const reason = refusal && refusalText(refusal);
          return (
            <option key={option} value={option} disabled={reason !== null} title={reason ?? undefined}>
              {labelText(label)}
            </option>
          );
        })}
      </select>
      {problem !== null && <span className="problem">{problem}</span>}
    </>
  );
}

function ToggleField({ field, on, ...props }: Props & { field: FieldView; on: boolean }) {
  const [problem, setProblem] = useState<Text | null>(null);
  const label = labelOf(field);
  return (
    <>
      <input
        type="checkbox"
        checked={on}
        aria-label={label}
        {...says(label)}
        onChange={(event) =>
          setProblem(answer(props, field.address, { Toggle: event.target.checked }))
        }
      />
      {problem !== null && <span className="problem">{problem}</span>}
    </>
  );
}

/** A reference as a panel reads it, whether the field sets it or only shows it. */
type Reference = Extract<FieldView["content"], { Reference: unknown }>["Reference"];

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
  reference,
  adds,
  ...props
}: Props & { field: FieldView; reference: Reference; adds?: boolean }) {
  const { session, interaction } = props;
  const [problem, setProblem] = useState<Text | null>(null);
  const { names, fallback, candidates, optional, unavailable } = reference;
  const label = labelOf(field);
  const none = reference.none === null ? null : fieldLabel(reference.none);
  const dropdown = candidates.length > 0;
  const shown = names ?? fallback;
  // One that adds a row takes the subject as a row to add.
  const naming = (subject: Subject | null): FieldAnswer =>
    adds && subject !== null ? { AddRow: subject } : { Name: subject };
  // Where a dropdown offers naming nothing, that is how it is cleared.
  const cleared = optional && names && !dropdown;
  const at = candidates.findIndex((one) => names !== null && same(one.subject, names));
  const prompt = adds ? t("field.reference.add", label) : t("field.reference.choose");
  const request = interaction.shown().request;
  const asked = asks(field, request) ? request : null;
  const offer = reference.pick;
  const pick = offer && !asked && (
    <button
      {...says(offer.hint === null ? undefined : fieldLabel(offer.hint))}
      onClick={() => interaction.ask(offer.pick)}
    >
      {offer.label !== null
        ? fieldLabel(offer.label)
        : adds
          ? t("field.reference.add", label)
          : t("field.reference.pick", kindWords[reference.of].name)}
    </button>
  );
  return (
    <div className="row">
      {shown === null ? null : names === null && none ? (
        // One that only stands in shows inside what naming nothing is called.
        <span className="standin">
          {none} (
          <Link subjects={[shown]} label={titleOf(shown, session)} interaction={interaction} />)
        </span>
      ) : (
        <Link subjects={[shown]} label={titleOf(shown, session)} interaction={interaction} />
      )}
      {shown === null && !dropdown && none && <span className="none">{none}</span>}
      <span className="rest">
        {dropdown && (
          <select
            value={at < 0 ? "" : at}
            aria-label={label}
            onChange={(event) => {
              const chosen = event.target.value;
              const to = chosen === "" ? null : candidates[Number(chosen)].subject;
              setProblem(answer(props, field.address, naming(to)));
            }}
          >
            {optional ? (
              <option value="">{none}</option>
            ) : (
              names === null && (
                <option value="" disabled>
                  {prompt}
                </option>
              )
            )}
            {candidates.map(({ subject, refusal }, option) => {
              const reason = refusal && refusalText(refusal);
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
        {adds && !dropdown && unavailable !== null && (
          // Nothing to add right now: the control stays, and says why.
          <button disabled {...says(undefined, undefined, fieldLabel(unavailable))}>
            {prompt}
          </button>
        )}
        {asked && <Prompt request={asked} {...props} />}
        {pick}
        <Offers {...props} address={field.address} actions={reference.actions} />
        {cleared && (
          <AnswerButton
            {...props}
            address={field.address}
            given={{ Name: null }}
            label={t("field.reference.clear")}
            title={t("field.reference.clear")}
          />
        )}
      </span>
      {problem !== null && <span className="problem">{problem}</span>}
    </div>
  );
}

/** What a row, a list or a reference offers to do, each as a button. */
function Offers({
  address,
  actions,
  ...props
}: Props & { address: FieldAddress; actions: RowAction[] }) {
  return actions.map((action) => {
    const label = t(`row_action.${action}`);
    return (
      <AnswerButton
        key={action}
        {...props}
        address={address}
        given={{ Run: action }}
        label={label}
        title={label}
      />
    );
  });
}

/** The control that takes a row out of its list, where it can be taken out. */
function RowRemoval({ row, ...props }: Props & { row: RowView }) {
  return (
    row.removable && (
      <AnswerButton
        {...props}
        address={row.address}
        given="RemoveRow"
        label={t("row.remove.symbol")}
        title={t("row.remove")}
      />
    )
  );
}

/**
 * A row of a list: its first field says what the row is, and its other
 * fields and the commands on the row are the rest of it.
 */
function ListRow({ row, ...props }: Props & { row: RowView }) {
  const [first, ...others] = row.fields;
  if (row.title !== null) return <RowGroup row={row} title={labelText(row.title)} {...props} />;
  return (
    <div className="row">
      {first && <FieldControl field={first} {...props} />}
      <span className="rest">
        {others.map((field, at) => (
          <FieldControl key={at} field={field} {...props} />
        ))}
        <Offers {...props} address={row.address} actions={row.actions} />
        {row.movable_up && (
          <AnswerButton
            {...props}
            address={row.address}
            given="MoveRowUp"
            label={t("row.up.symbol")}
            title={t("row.up")}
          />
        )}
        {row.movable_down && (
          <AnswerButton
            {...props}
            address={row.address}
            given="MoveRowDown"
            label={t("row.down.symbol")}
            title={t("row.down")}
          />
        )}
        <RowRemoval row={row} {...props} />
      </span>
    </div>
  );
}

/**
 * A row that has a title: the title with the commands on the row, then its
 * fields, each under its label as the fields of a subject are.
 */
function RowGroup({ row, title, ...props }: Props & { row: RowView; title: Text }) {
  return (
    <div className="group">
      <div className="row">
        <span className="title">{title}</span>
        <span className="rest">
          <RowRemoval row={row} {...props} />
        </span>
      </div>
      <LabelledFields fields={row.fields} {...props} />
    </div>
  );
}

/** The control a field shows as, by its kind. */
function FieldControl({ field, ...props }: Props & { field: FieldView }) {
  const content = field.content;
  if ("Text" in content) {
    // A value set from elsewhere starts the control anew.
    const held = content.Text.value;
    return <TextField key={held} field={field} held={held} {...props} />;
  }
  if ("BoundedNumber" in content) {
    const { value, most } = content.BoundedNumber;
    const held = String(value);
    return <BoundedNumberField key={held} field={field} held={held} most={most} {...props} />;
  }
  if ("Choice" in content) return <ChoiceField field={field} {...content.Choice} {...props} />;
  if ("Toggle" in content) return <ToggleField field={field} on={content.Toggle.on} {...props} />;
  if ("Reference" in content) {
    return <ReferenceField field={field} reference={content.Reference} {...props} />;
  }
  if ("Shown" in content) {
    // One that is only shown is a reference with no way to set it.
    const reference: Reference = {
      ...content.Shown,
      fallback: null,
      optional: false,
      candidates: [],
      unavailable: null,
      pick: null,
      actions: [],
    };
    return <ReferenceField field={field} reference={reference} {...props} />;
  }
  if ("Operation" in content) {
    // What it asks is no layout command: a hub command, sent as it is.
    const { action, is_under_way } = content.Operation;
    const command = props.interaction.fieldHubCommand(field.address, { Run: action });
    return (
      <div className="row">
        <button
          disabled={command === null}
          aria-busy={is_under_way}
          onClick={() => command && void props.session.hubCommand(command)}
        >
          {t(`row_action.${action}`)}
        </button>
      </div>
    );
  }
  if ("Group" in content) {
    return (
      <div className="list">
        <div className="group">
          <LabelledFields fields={content.Group.fields} {...props} />
        </div>
      </div>
    );
  }
  const { rows, add, actions } = content.List;
  const adding = add && "Reference" in add.content ? add.content.Reference : null;
  return (
    <div className="list">
      {rows.map((row) => (
        <ListRow key={JSON.stringify(row.address)} row={row} {...props} />
      ))}
      {add && adding && <ReferenceField field={add} reference={adding} adds {...props} />}
      {actions.length > 0 && (
        <div className="row">
          <Offers {...props} address={field.address} actions={actions} />
        </div>
      )}
    </div>
  );
}

/** The fields of a subject, each under its label. */
function Fields({ subject, ...props }: Props & { subject: Subject }) {
  return <LabelledFields fields={props.interaction.fields(subject)} {...props} />;
}

/** Fields, each under its label. */
function LabelledFields({ fields, ...props }: Props & { fields: FieldView[] }) {
  return (
    <div className="fields">
      {fields.map((field) => (
        <div key={JSON.stringify(field.address)} className="field">
          <span className="label">{labelOf(field)}</span>
          <FieldControl field={field} {...props} />
        </div>
      ))}
    </div>
  );
}

/** Marks, as a row or a heading shows them. */
function Marks({ marks }: { marks: Mark[] }) {
  return marks.map((mark) => (
    <span key={mark} className="mark">
      {markText(mark)}
    </span>
  ));
}

/** The parts of one status slot: words, panel handles, and a bar for progress. */
function StatusParts({ parts, session, interaction }: Props & { parts: StatusPart[] }) {
  return parts.map((part, at) => {
    if ("Subject" in part) {
      return (
        <Link
          key={at}
          subjects={[part.Subject]}
          label={titleOf(part.Subject, session)}
          interaction={interaction}
        />
      );
    }
    if ("Progress" in part) {
      const { done, total } = part.Progress;
      return (
        // Drawn here: the browsers do not agree on how a progress element looks.
        <span
          key={at}
          className="progress"
          role="progressbar"
          aria-valuemin={0}
          aria-valuenow={done}
          aria-valuemax={total}
        >
          <span style={{ width: `${(100 * done) / total}%` }} />
        </span>
      );
    }
    return <span key={at}>{statusWords(part)}</span>;
  });
}

/**
 * A subject's status, the same wherever it shows: each piece under its
 * label, and one the user should see now in the colour of a problem.
 */
function Status({ status, ...props }: Props & { status: StatusSlot[] }) {
  if (status.length === 0) return null;
  return (
    <dl className="status">
      {status.map(({ label, needs_attention, parts }) => (
        <div key={label} className={needs_attention ? "problem" : undefined}>
          <dt>{statusLabel(label)}</dt>
          <dd>
            <StatusParts parts={parts} {...props} />
          </dd>
        </div>
      ))}
    </dl>
  );
}

/** The actions a panel shows of a subject: those that sit in no bar or menu and create nothing the inventory lists. */
const ofSubject = (offers: Offered[], inInventory: Set<Action | null>) =>
  offers.filter(({ action, bar, menu }) => !bar && !menu && !inInventory.has(action));


/**
 * The actions offered for a subject that is not the selection, each a
 * control that selects the subject and runs the action on it: as a symbol
 * where a row has no room, else as its label.
 */
function SubjectActions({
  subject,
  offers,
  labelled,
  interaction,
}: {
  subject: Subject;
  offers: Offered[];
  labelled?: boolean;
  interaction: Interaction;
}) {
  return offers.map((offer) => {
    const Glyph = labelled ? undefined : offer.glyph;
    return (
      <button
        key={offer.action}
        className={Glyph && "icon"}
        disabled={offer.reason !== null}
        {...says(Glyph && offer.label, undefined, offer.reason)}
        aria-label={Glyph && offer.label}
        onClick={() => {
          interaction.select({ Subject: subject });
          interaction.run(offer.action);
        }}
      >
        {Glyph ? <Glyph size={14} aria-hidden /> : offer.label}
      </button>
    );
  });
}

/**
 * A subject as a list shows it: its panel handle and marks, the actions
 * offered for it, and under them its status as the inspector shows it. The inventory lists every
 * subject so, and connecting mode the hubs it waits for.
 */
function SubjectRow({
  subject,
  title,
  marks,
  status,
  offers,
  labelled,
  current,
  attention,
  session,
  interaction,
}: Props & {
  subject: Subject;
  title: Text;
  marks: Mark[];
  /** Its status, where the list shows it. */
  status: StatusSlot[];
  offers: Offered[];
  labelled?: boolean;
  current?: boolean;
  /** Whether its status has something the user should see now. */
  attention?: boolean;
}) {
  return (
    <div className={attention ? "row attention" : "row"} aria-current={current}>
      <Link subjects={[subject]} label={title} interaction={interaction} />
      <span className="rest">
        <Marks marks={marks} />
        <SubjectActions
          subject={subject}
          offers={offers}
          labelled={labelled}
          interaction={interaction}
        />
      </span>
      <Status status={status} session={session} interaction={interaction} />
    </div>
  );
}

/**
 * The panel that lists subjects by kind, each kind a section that folds,
 * each row a subject with its marks, actions and status, and holds the
 * actions that create one. Under them it holds the notices.
 */
function Inventory({
  session,
  interaction,
  offers,
  hidden,
}: Props & { offers: Offered[]; hidden: boolean }) {
  const selection = interaction.selection();
  const selected = selection && "Subject" in selection ? selection.Subject : null;
  const [folded, setFolded] = useState<Partial<Record<SubjectKind, boolean>>>({});
  const [statusShown, setStatusShown] = useState(true);
  const sections = interaction.inventory();
  // A section with a subject the user should see now unfolds when that
  // comes up. The user can fold it again.
  const wanting = sections
    .filter(({ rows }) => rows.some((row) => row.needs_attention))
    .map(({ kind }) => kind)
    .join();
  useEffect(() => {
    if (wanting === "") return;
    const unfolded = Object.fromEntries(wanting.split(",").map((kind) => [kind, false]));
    setFolded((was) => ({ ...was, ...unfolded }));
  }, [wanting]);
  const isShut = (kind: SubjectKind, startsUnfolded: boolean) => folded[kind] ?? !startsUnfolded;
  const inInventory = new Set(sections.map(({ create }) => create));
  // Only of the rows that show: a folded section asks nothing of the core.
  const listed = sections
    .filter(({ kind, starts_unfolded }) => !hidden && !isShut(kind, starts_unfolded))
    .flatMap(({ rows }) => rows.map(({ subject }) => subject));
  const cards = interaction.subjectCards(listed);
  return (
    <aside id="inventory" hidden={hidden}>
      <div className="sections">
        <label className="check">
          <input
            type="checkbox"
            checked={statusShown}
            onChange={() => setStatusShown(!statusShown)}
          />
          {t("inventory.status_shown")}
        </label>
        {sections.map(({ kind, create, starts_unfolded, rows }) => {
          const { plural } = kindWords[kind];
          const offer = offers.find(({ action }) => action === create);
          const shut = isShut(kind, starts_unfolded);
          return (
            <section key={kind}>
              <h3>
                <button
                  className={rows.some((row) => row.needs_attention) ? "fold attention" : "fold"}
                  aria-expanded={!shut}
                  onClick={() => setFolded({ ...folded, [kind]: !shut })}
                >
                  {shut ? (
                    <ChevronRight size={12} aria-hidden />
                  ) : (
                    <ChevronDown size={12} aria-hidden />
                  )}
                  {plural} <span className="count">{rows.length}</span>
                </button>
                {offer && (
                  // What is created shows: its section unfolds.
                  <span onClick={() => setFolded({ ...folded, [kind]: false })}>
                    <ActionButton offer={offer} interaction={interaction} />
                  </span>
                )}
              </h3>
              {!shut &&
                rows.map(({ subject, title, marks, needs_attention }) => {
                  const card = cards.get(JSON.stringify(subject));
                  return (
                    <SubjectRow
                      key={JSON.stringify(subject)}
                      subject={subject}
                      title={titleText(title)}
                      marks={marks}
                      status={statusShown && card ? card.status : []}
                      offers={card ? ofSubject(shownAs(card.offers), inInventory) : []}
                      current={selected !== null && same(selected, subject)}
                      attention={needs_attention}
                      session={session}
                      interaction={interaction}
                    />
                  );
                })}
            </section>
          );
        })}
      </div>
      <Events session={session} />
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
    if (selected && referencesTo(selected, subject, interaction).shown) continue;
    const kind = subjectKind(subject);
    const key = `${relation} ${kind}`;
    const label =
      relation in RELATION_LABELS
        ? t(RELATION_LABELS[relation as keyof typeof RELATION_LABELS])
        : kindWords[kind].plural;
    const group = groups.get(key) ?? { label, subjects: [] };
    groups.set(key, group);
    group.subjects.push(subject);
  }
  if (groups.size === 0) return null;
  const row = (subject: Subject) => {
    const title = titleOf(subject, session);
    const { count: n, remove } = selected
      ? referencesTo(subject, selected, interaction)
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
    "Subject" in selection ? interaction.fields(selection.Subject) : [];
  // A request that a field shown here asks for says so at that field.
  const prompted = fields.some((field) => asks(field, request)) ? null : request;
  const described = "Subject" in selection ? interaction.description(selection.Subject) : null;
  const title = described
    ? titleText(described.title)
    : count("Tracks" in selection ? selection.Tracks.length : 0, "Track");
  // What a set of tracks covers beside the tracks themselves.
  const also = (["Block", "Marker", "Switch"] as SubjectKind[])
    .map((kind) => {
      const n = context.covered.filter((e) => subjectKind(e) === kind).length;
      return n ? count(n, kind) : null;
    })
    .filter((line) => line !== null);
  const status = described?.status ?? [];
  // Those every kind has in its own way come first, as they did apart.
  const lines = [...shown.filter(({ common }) => common), ...shown.filter(({ common }) => !common)];
  return (
    <aside id="inspector" hidden={hidden}>
      <h2>
        {title}
        {described && <Marks marks={described.marks} />}
      </h2>
      {status.length > 0 && (
        <>
          <h3>{t("inspector.status")}</h3>
          <Status status={status} session={session} interaction={interaction} />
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
          <div className="actions">
            {lines.map((offer) => (
              <ActionLine key={offer.action} offer={offer} interaction={interaction} />
            ))}
          </div>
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

/** Whether there is something for the notices to show. */
const somethingToNote = (session: Session) =>
  session.rejection !== null || session.notices().length > 0;

/**
 * What happened that the user should know about, at the foot of the
 * inventory: the host's rejection of what this client last asked, which
 * is this client's alone and goes with the next thing asked, and the
 * notices of the simulation, which stand for everyone until dismissed. In
 * edit mode they are those of the resting state, which persistent state
 * holds.
 */
function Events({ session }: { session: Session }) {
  const notices = session.notices();
  if (!somethingToNote(session)) return null;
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
    <section id="events">
      <h3>
        {t("notices.heading")}
        <button className="all" onClick={() => void session.dismissEverything()}>
          {t("notice.dismiss_all")}
        </button>
      </h3>
      {session.rejection !== null && (
        <p className="rejection">
          <span>{t("reason.rejected", JSON.stringify(session.rejection))}</span>
          {dismiss(() => session.dismissRejection())}
        </p>
      )}
      {notices.map((notice) => (
        <p key={JSON.stringify(notice)}>
          <span>{wording(notice, session)}</span>
          {dismiss(() => void session.dismissNotice(notice))}
        </p>
      ))}
    </section>
  );
}

/**
 * Connecting mode, over the canvas for as long as it lasts: the hubs it
 * waits for, each as the inventory lists it with what can be done about it
 * now, whether it waits for them or for the user, and the way back to edit
 * mode.
 */
function ConnectingDialog({ session, interaction }: Props) {
  const view = interaction.connectingView();
  if (view === null) return null;
  const hubs: Subject[] = view.hubs_with_binding.map((hub) => ({ Hub: hub }));
  const cards = interaction.subjectCards(hubs);
  return (
    <div id="connecting">
      <section
        role="dialog"
        aria-label={t("connecting.heading")}
        className={view.is_hub_being_prepared ? undefined : "waits"}
      >
        <h3>{t("connecting.heading")}</h3>
        <p>{t(view.is_hub_being_prepared ? "connecting.under_way" : "connecting.waits_for_user")}</p>
        {hubs.map((subject) => {
          const card = cards.get(JSON.stringify(subject));
          const usable = shownAs(card?.offers ?? []).filter(({ reason }) => reason === null);
          return (
            <SubjectRow
              key={JSON.stringify(subject)}
              subject={subject}
              title={titleOf(subject, session)}
              marks={[]}
              status={card?.status ?? []}
              offers={ofSubject(usable, new Set())}
              labelled
              session={session}
              interaction={interaction}
            />
          );
        })}
        <button className="cancel" onClick={() => interaction.run("ModeEdit")}>
          {t("connecting.cancel")}
        </button>
      </section>
    </div>
  );
}

/**
 * Over the whole page once the connection to the host has ended: nothing
 * under it is current or can be acted on, and loading the page anew is the
 * way back. The page is loaded anew only once the host is reachable: one
 * loaded while it is not would not be the host's.
 */
function HostLostDialog({ session }: { session: Session }) {
  const [check, setCheck] = useState<"none" | "under_way" | "unreachable">("none");
  if (!session.hostConnectionEnded) return null;
  const reload = async () => {
    setCheck("under_way");
    if (await session.isHostReachable()) location.reload();
    else setCheck("unreachable");
  };
  return (
    <div id="host-lost">
      <section role="alertdialog" aria-label={t("host_lost.heading")}>
        <h3>{t("host_lost.heading")}</h3>
        <p>{t("host_lost.explanation")}</p>
        {check === "unreachable" && <p className="problem">{t("host_lost.unreachable")}</p>}
        <button
          autoFocus
          aria-busy={check === "under_way"}
          disabled={check === "under_way"}
          onClick={() => void reload()}
        >
          {t("host_lost.reload")}
        </button>
      </section>
    </div>
  );
}

/** A hint in words, or `null` for one there is nothing to say of. */
function HintWords({ hint, session, offers }: { hint: Hint; session: Session; offers: Offered[] }) {
  const wording = session.hintWording(hint);
  if (wording === null) return null;
  if ("Named" in wording) return <span>{t(`hint.${wording.Named}`)}</span>;
  if ("Prompt" in wording) return <span>{promptText(wording.Prompt)}</span>;
  if ("Title" in wording) return <span>{titleText(wording.Title)}</span>;
  if ("HomeOf" in wording) return <span>{t("hint.home", titleText(wording.HomeOf))}</span>;
  const offer = offers.find(({ action }) => action === wording.Action);
  return offer ? (
    <Said what={offer.label} keys={offer.shortcut} reason={offer.reason ?? undefined} />
  ) : null;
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

/**
 * The toolbar button that shows and shuts a side panel. It is `urgent`
 * while its panel is shut over something the user should see.
 */
function PanelToggle({
  side,
  open,
  toggle,
  urgent,
}: {
  side: Side;
  open: boolean;
  toggle: (side: Side) => void;
  urgent?: boolean;
}) {
  const label = t(`panel.${side}`);
  const Icon = side === "inventory" ? PanelLeft : PanelRight;
  return (
    <button
      className={[side === "inventory" ? "icon" : "icon end", urgent && "urgent"]
        .filter(Boolean)
        .join(" ")}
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
  const sections = interaction.inventory();
  const inInventory = new Set(sections.map(({ create }) => create));
  const wantsAttention = sections.some(({ rows }) => rows.some((row) => row.needs_attention));
  return (
    <>
      <div id="toolbar">
        <PanelToggle
          side="inventory"
          open={open.inventory}
          toggle={toggle}
          urgent={!open.inventory && (somethingToNote(session) || wantsAttention)}
        />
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
        shown={ofSubject(offers, inInventory)}
      />
      <ConnectingDialog session={session} interaction={interaction} />
      <StatusBar session={session} interaction={interaction} offers={offers} />
      <Tooltip />
      <HostLostDialog session={session} />
    </>
  );
}

/**
 * Mounts, in place of the panels, the dialog of a page that was given a
 * daemon by its address and did not reach it. Loading the page anew tries
 * again.
 */
export function mountDaemonUnreachable(root: HTMLElement, address: string) {
  createRoot(root).render(
    <div id="host-lost">
      <section role="alertdialog" aria-label={t("daemon_unreachable.heading")}>
        <h3>{t("daemon_unreachable.heading")}</h3>
        <p>{t("daemon_unreachable.explanation", address)}</p>
        <button autoFocus onClick={() => location.reload()}>
          {t("daemon_unreachable.retry")}
        </button>
      </section>
    </div>,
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
