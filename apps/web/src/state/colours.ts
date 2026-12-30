/** White on the deep one and black on the pale one can be read; so can both as text on what lies behind them. */
export const COLOURS = {
  graphite: { deep: "#54585f", pale: "#b9bdc6" },
  blue: { deep: "#1f60b8", pale: "#7fb2f5" },
  teal: { deep: "#07737a", pale: "#58c7cc" },
  green: { deep: "#27752f", pale: "#7ccb84" },
  olive: { deep: "#66690c", pale: "#c8c95a" },
  amber: { deep: "#8c5a00", pale: "#edb550" },
  orange: { deep: "#b5440a", pale: "#fb9d6b" },
  red: { deep: "#bd2a26", pale: "#ff9790" },
  pink: { deep: "#b02c73", pale: "#f595c5" },
  violet: { deep: "#6a45b5", pale: "#bda5f5" },
} as const;
export type Colour = keyof typeof COLOURS;

/** Those that somebody can give to the whole application. The others say something already, or look like one of these. */
export const CHOICE = ["blue", "teal", "green", "orange", "pink", "violet"] as const satisfies readonly Colour[];

/** So much of one colour laid over another. */
export function blend(over: string, under: string, share: number): string {
  const part = (colour: string, at: number) => Number.parseInt(colour.slice(at, at + 2), 16);
  const mixed = [1, 3, 5].map((at) => Math.round(part(over, at) * share + part(under, at) * (1 - share)));
  return `#${mixed.map((value) => value.toString(16).padStart(2, "0")).join("")}`;
}
