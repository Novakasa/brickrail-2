/**
 * The colours of the whole UI. Everything but a train, a marker and a
 * signal is a neutral: a grey of some lightness, tinted a little toward one
 * hue. What a thing is decides which tone it has, and the tones keep their
 * order from the ground to the strongest ink in both the light and the dark
 * theme.
 *
 * Colours are OKLCH, where equal steps of lightness look equal whatever the
 * hue.
 */

/**
 * The lightness of each tone, in the light theme and in the dark one,
 * listed from the ground up. The dark list is not the light one mirrored:
 * its ground is no black, and its surfaces lie above the ground.
 */
const TONES = {
  /** The canvas and the page. */
  ground: [0.99, 0.2],
  /** A panel of the page: the inspector, a menu. */
  surface: [0.995, 0.25],
  /** The inside of a block's panel. */
  panel: [0.93, 0.265],
  /** The grid of cells. */
  grid: [0.82, 0.31],
  /** The border of a panel of the page. */
  edge: [0.88, 0.34],
  /** A block's band, and the border of its panel. */
  band: [0.72, 0.38],
  /**
   * The inner part of the rail. In the dark theme it is out of the order:
   * a groove darker than the ground, in a rail that is bright.
   */
  inner: [0.8, 0.13],
  /** Text that is unavailable. */
  faint: [0.625, 0.52],
  /** The ring of what is hovered. */
  hover: [0.47, 0.675],
  /** Text of less weight. */
  muted: [0.43, 0.71],
  /** The rail, and all that is drawn as line. */
  ink: [0.26, 0.845],
  /** Text, and the ring of what is selected. */
  strong: [0.12, 0.95],
} as const;
export type Tone = keyof typeof TONES;

/**
 * The lightness and chroma of a train's colour in each theme, by where it
 * shows: its body, the stretch of rail it is in and the rail it holds. The
 * body and the stretch are one colour, so that a train is the same wherever
 * it shows, set against the rail's outer part: dark in the light theme and
 * light in the dark one. What it holds is paler.
 */
const TRAIN = {
  body: [[0.72, 0.14], [0.55, 0.17]],
  stretch: [[0.72, 0.14], [0.55, 0.17]],
  held: [[0.88, 0.05], [0.3, 0.08]],
} as const;
export type TrainPart = keyof typeof TRAIN;

/**
 * The colours that say something of their own: what an edit adds and
 * removes, what may be picked, a problem and a notice. Lightness in each
 * theme, chroma and hue.
 */
const SIGNALS = {
  added: [0.62, 0.72, 0.1, 185],
  removed: [0.6, 0.7, 0.14, 5],
  candidate: [0.68, 0.74, 0.17, 145],
  bad: [0.5, 0.74, 0.15, 25],
  notice: [0.95, 0.3, 0.06, 95],
  noticeEdge: [0.82, 0.45, 0.1, 95],
} as const;
export type Signal = keyof typeof SIGNALS;

export type Settings = {
  dark: boolean;
  /** The hue the neutrals are tinted toward, in degrees. */
  hue: number;
  /** How strongly: the chroma of the neutrals, none for pure grey. */
  tint: number;
  /** How far apart the tones lie: one as listed, less for a flatter look. */
  contrast: number;
};

const STORED = "brickrail.theme";
const defaults = (): Settings => ({
  dark: window.matchMedia("(prefers-color-scheme: dark)").matches,
  hue: 190,
  tint: 0.01,
  contrast: 1,
});

function load(): Settings {
  try {
    return { ...defaults(), ...JSON.parse(localStorage.getItem(STORED) ?? "{}") };
  } catch {
    return defaults();
  }
}

let settings = load();
const listeners: (() => void)[] = [];

/** The lightness the tones are spread about by the contrast. */
const PIVOT = 0.57;

/** A neutral tone as a CSS colour. */
export function tone(name: Tone, alpha = 1): string {
  const listed = TONES[name][settings.dark ? 1 : 0];
  const l = Math.min(0.995, Math.max(0.08, PIVOT + (listed - PIVOT) * settings.contrast));
  // Less chroma toward white and black, where the same chroma shows more.
  const c = settings.tint * (1 - (2 * l - 1) ** 4);
  return `oklch(${l.toFixed(3)} ${c.toFixed(4)} ${settings.hue}${alpha < 1 ? ` / ${alpha}` : ""})`;
}

/**
 * A train's colour, from its id until the user can choose one: hues a
 * golden angle apart, so that trains with neighbouring ids differ most.
 */
export function trainTone(id: number, part: TrainPart = "body"): string {
  const [l, c] = TRAIN[part][settings.dark ? 1 : 0];
  return `oklch(${l} ${c} ${((200 + id * 137.508) % 360).toFixed(1)})`;
}

/** A signal colour as a CSS colour. */
export function signal(name: Signal, alpha = 1): string {
  const [light, dark, c, h] = SIGNALS[name];
  return `oklch(${settings.dark ? dark : light} ${c} ${h}${alpha < 1 ? ` / ${alpha}` : ""})`;
}

/** Gives the page's stylesheet the colours, as custom properties. */
function apply() {
  const root = document.documentElement.style;
  root.colorScheme = settings.dark ? "dark" : "light";
  for (const name of Object.keys(TONES) as Tone[]) {
    root.setProperty(`--${name}`, tone(name));
  }
  root.setProperty("--wash", tone("strong", 0.1));
  root.setProperty("--bad", signal("bad"));
  root.setProperty("--notice", signal("notice"));
  root.setProperty("--notice-edge", signal("noticeEdge"));
}
apply();

/** Calls `listener` whenever the colours change. */
export function onThemeChange(listener: () => void) {
  listeners.push(listener);
}

function change(next: Settings) {
  settings = next;
  try {
    localStorage.setItem(STORED, JSON.stringify(settings));
  } catch {
    // Not kept, then: the theme still holds for as long as the page is open.
  }
  apply();
  for (const listener of listeners) listener();
}

/**
 * The knobs of the theme as an overlay, shown when the page is opened with
 * `?theme`: what is set is applied at once and kept for the next visit.
 */
export function showThemeKnobs() {
  const box = document.createElement("form");
  box.style.cssText =
    "position:fixed;right:8px;bottom:8px;padding:8px 10px;display:grid;" +
    "grid-template-columns:auto 140px 3.5em;gap:4px 8px;align-items:center;" +
    "background:var(--surface);color:var(--strong);border:1px solid var(--edge);" +
    "border-radius:6px;font-size:12px";
  const sliders: [key: "hue" | "tint" | "contrast", min: number, max: number, step: number][] = [
    ["hue", 0, 360, 1],
    ["tint", 0, 0.05, 0.001],
    ["contrast", 0.5, 1.15, 0.01],
  ];
  const fill = () => {
    box.replaceChildren();
    const dark = document.createElement("input");
    dark.type = "checkbox";
    dark.checked = settings.dark;
    dark.addEventListener("change", () => change({ ...settings, dark: dark.checked }));
    const label = document.createElement("label");
    label.style.gridColumn = "1 / -1";
    label.append(dark, " dark");
    box.append(label);
    for (const [key, min, max, step] of sliders) {
      const input = document.createElement("input");
      input.type = "range";
      Object.assign(input, { min, max, step, value: settings[key] });
      const shown = document.createElement("span");
      shown.textContent = String(settings[key]);
      input.addEventListener("input", () => {
        shown.textContent = input.value;
        change({ ...settings, [key]: Number(input.value) });
      });
      box.append(key, input, shown);
    }
    const reset = document.createElement("button");
    reset.type = "button";
    reset.textContent = "Reset";
    reset.style.cssText = "grid-column:1 / -1;padding:2px 8px";
    reset.addEventListener("click", () => {
      change({ ...defaults(), dark: settings.dark });
      fill();
    });
    box.append(reset);
  };
  fill();
  document.body.append(box);
}
