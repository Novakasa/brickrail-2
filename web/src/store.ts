/** Where a layout store keeps its documents: text by key. */
export interface KeyValue {
  get(key: string): string | null;
  set(key: string, value: string): void;
  remove(key: string): void;
  keys(): string[];
}

/** A store that lasts as long as the page: for tests, and where the browser gives none. */
export function memoryStorage(): KeyValue {
  const entries = new Map<string, string>();
  return {
    get: (key) => entries.get(key) ?? null,
    set: (key, value) => void entries.set(key, value),
    remove: (key) => void entries.delete(key),
    keys: () => [...entries.keys()],
  };
}

/**
 * The browser's own storage, which outlasts the page. A browser may refuse
 * it, in a private window or with site data blocked: what it refuses is kept
 * in memory, so the page works and forgets on reload.
 */
export function browserStorage(): KeyValue {
  const memory = memoryStorage();
  let refused = false;
  const attempt = <T>(work: () => T, otherwise: () => T): T => {
    if (refused) return otherwise();
    try {
      return work();
    } catch (error) {
      console.error("the browser's storage is not to be had; layouts last until reload", error);
      refused = true;
      return otherwise();
    }
  };
  return {
    get: (key) => attempt(() => localStorage.getItem(key), () => memory.get(key)),
    set: (key, value) => {
      // What is written is kept in memory too, so nothing is lost from the
      // page if the browser refuses from some write on.
      memory.set(key, value);
      attempt(() => localStorage.setItem(key, value), () => {});
    },
    remove: (key) => {
      memory.remove(key);
      attempt(() => localStorage.removeItem(key), () => {});
    },
    keys: () =>
      attempt(
        () =>
          Array.from({ length: localStorage.length }, (_, index) =>
            localStorage.key(index),
          ).filter((key): key is string => key !== null),
        () => memory.keys(),
      ),
  };
}

const SAVED = "brickrail/saved/";
const WORKING = "brickrail/working/";
const STATE = "brickrail/state/";
const OPEN = "brickrail/open";

/** A layout as the store holds it, each document in its stored form. */
export type StoredLayout = {
  /** The working copy where there is one, else the saved copy. */
  layout: string;
  /** Whether a working copy differs from the saved copy. */
  unsaved: boolean;
  /** Persistent state, if any was recorded. */
  state: string | null;
};

/**
 * The layout store: the named layouts a host knows, each with a saved copy,
 * a working copy while it has unsaved changes, and its persistent state. See
 * "The layout store" in `docs/design/architecture.md`.
 */
export class LayoutStore {
  constructor(private storage: KeyValue) {}

  /** The names of the layouts, in order. */
  names(): string[] {
    return this.storage
      .keys()
      .filter((key) => key.startsWith(SAVED))
      .map((key) => key.slice(SAVED.length))
      .sort((a, b) => a.localeCompare(b));
  }

  has(name: string): boolean {
    return this.storage.get(SAVED + name) !== null;
  }

  read(name: string): StoredLayout | null {
    const saved = this.storage.get(SAVED + name);
    if (saved === null) return null;
    const working = this.storage.get(WORKING + name);
    return {
      layout: working ?? saved,
      unsaved: working !== null && working !== saved,
      state: this.storage.get(STATE + name),
    };
  }

  /** Adds a layout whose saved copy is `layout`. */
  create(name: string, layout: string) {
    this.storage.set(SAVED + name, layout);
  }

  /** Keeps `layout` as the working copy: the layout has unsaved changes. */
  writeWorking(name: string, layout: string) {
    this.storage.set(WORKING + name, layout);
  }

  /** Discards the working copy: the layout is as it was last saved. */
  dropWorking(name: string) {
    this.storage.remove(WORKING + name);
  }

  /** Makes `layout` the saved copy. */
  save(name: string, layout: string) {
    this.storage.set(SAVED + name, layout);
    this.storage.remove(WORKING + name);
  }

  writeState(name: string, state: string) {
    this.storage.set(STATE + name, state);
  }

  rename(name: string, to: string) {
    for (const part of [SAVED, WORKING, STATE]) {
      const document = this.storage.get(part + name);
      if (document === null) continue;
      this.storage.set(part + to, document);
      this.storage.remove(part + name);
    }
    if (this.lastOpen() === name) this.setLastOpen(to);
  }

  remove(name: string) {
    for (const part of [SAVED, WORKING, STATE]) this.storage.remove(part + name);
  }

  /** The layout that was open last, to open again. */
  lastOpen(): string | null {
    return this.storage.get(OPEN);
  }

  setLastOpen(name: string) {
    this.storage.set(OPEN, name);
  }

  /** `wanted`, or `wanted` with the first number that makes it a new name. */
  freeName(wanted: string): string {
    if (!this.has(wanted)) return wanted;
    for (let n = 2; ; n += 1) {
      if (!this.has(`${wanted} ${n}`)) return `${wanted} ${n}`;
    }
  }
}
