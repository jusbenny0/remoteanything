/** Why an update did not work, as far as a person can do something with it. */
export type Problem = "signature" | "wentBack" | "download" | "other";

/** The agent tells it in English only. A test compares these words with its source. */
const SIGNS: [Problem, RegExp][] = [
  // Goes on with the reason, which may contain any of the others.
  ["wentBack", /^the version from before /],
  ["signature", /the signature of the release|the release is not signed/],
  ["download", /cannot look for the new version|the download /],
];

export const problemOf = (message: string): Problem => SIGNS.find(([, sign]) => sign.test(message))?.[0] ?? "other";

/** Whether `1.10.0` comes after `1.9.0`. */
export function isLater(version: string, than: string): boolean {
  const [a, b] = [version, than].map((each) => each.split(".").map(Number));
  const at = a!.findIndex((part, i) => part !== b![i]);
  return at >= 0 && a![at]! > (b![at] ?? 0);
}
