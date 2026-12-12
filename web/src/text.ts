import { entries, type Entry } from "./text-entries";

declare const made: unique symbol;

/**
 * Text the user reads. Only this module makes one, so a part of the UI that
 * takes a `Text` cannot be handed a string written where it is used.
 */
export type Text = string & { readonly [made]: true };

type Key = keyof typeof entries;
type Parts<K extends Key> = (typeof entries)[K]["text"] extends (
  ...parts: infer P
) => string
  ? P
  : [];

/** Whether placeholders show marked: the page was opened with `?text`. */
const marking = new URLSearchParams(location.search).has("text");

/** The text of an entry, made from the parts of it that vary. */
export function t<K extends Key>(key: K, ...parts: Parts<K>): Text {
  const entry: Entry = entries[key];
  const text = given(key, ...parts);
  return (marking && entry.placeholder ? `⟦${text}⟧` : text) as Text;
}

/**
 * The text of an entry that becomes the user's data, such as the name a new
 * train is given: theirs to change from then on, and never marked.
 */
export function given<K extends Key>(key: K, ...parts: Parts<K>): string {
  const { text }: Entry = entries[key];
  return typeof text === "string"
    ? text
    : (text as (...parts: unknown[]) => string)(...parts);
}

/** The user's own words, such as a name they gave, shown as they are. */
export const verbatim = (words: string): Text => words as Text;

/** No text: for a part that shows without any. */
export const NO_TEXT = "" as Text;
