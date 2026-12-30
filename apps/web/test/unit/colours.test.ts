import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { colourFor, colourOf } from "../../src/remotes/paint.ts";
import { blend, CHOICE, COLOURS } from "../../src/state/colours.ts";

const style = await readFile(new URL("../../src/style.css", import.meta.url), "utf8");

/** What the page stands on, as the style sheet has it. */
function tokens(selector: string): (name: string) => string {
  const block = style.slice(style.indexOf(`${selector} {`)).split("}")[0]!;
  return (name) => {
    const [, value = ""] = new RegExp(`--${name}: (#[0-9a-f]+);`).exec(block) ?? [];
    assert.ok(value, `${selector} has no ${name}`);
    return value.length === 4 ? `#${[...value.slice(1)].map((digit) => digit + digit).join("")}` : value;
  };
}
const LIGHT = tokens(":root");
const DARK = tokens(':root[data-theme="dark"]');

function light(colour: string): number {
  const [r, g, b] = [1, 3, 5].map((at) => {
    const part = Number.parseInt(colour.slice(at, at + 2), 16) / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
}
function contrast(a: string, b: string): number {
  const [x, y] = [light(a), light(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

for (const [theme, of, kind] of [["light", LIGHT, "deep"], ["dark", DARK, "pale"]] as const) {
  test(`every colour can be read and told apart when it is ${theme}`, () => {
    const bad: string[] = [];
    const see = (what: string, a: string, b: string, least: number) =>
      contrast(a, b) < least && bad.push(`${what} ${contrast(a, b).toFixed(2)}`);
    for (const [name, both] of Object.entries(COLOURS)) {
      const colour = both[kind];
      see(`${name}: text on it`, of("on-accent"), colour, 4.5);
      for (const ground of ["ground", "panel", "key", "soft", "chosen"]) see(`${name}: as text on ${ground}`, colour, of(ground), 4.5);
      see(`${name}: title`, of("ink"), blend(colour, of("ground"), 0.14), 4.5);
      see(`${name}: star beside the title`, colour, blend(colour, of("ground"), 0.14), 3);
      // On and off, and how far a slider is.
      see(`${name}: on beside off`, colour, of("key"), 3);
      see(`${name}: while it runs`, colour, blend(colour, of("key"), 0.12), 4.5);
      see(`${name}: slider`, colour, of("track"), 3);
      see(`${name}: sign on the disc`, "#ffffff", both.deep, 4.5);
    }
    see("what ends something", of("danger"), of("danger-soft"), 4.5);
    see("asked whether to end it", of("danger"), of("ground"), 4.5);
    assert.deepEqual(bad, []);
  });
}

test("a remote has the colour of its disc, other places have none", () => {
  assert.equal(colourOf("remote/vlc"), colourFor("vlc"));
  assert.equal(colourOf("remote/somebody-wrote-it"), colourFor("somebody-wrote-it"));
  assert.equal(colourOf("own/files/Folder%20one"), colourFor("own:files"));
  assert.equal(colourOf("mouse"), colourFor("own:mouse"));
  for (const place of ["remotes", "remotes/ready", "settings", "actions", "edit/1/0", "computers"] as const) assert.equal(colourOf(place), null);
  // Red says that something ends.
  assert.notEqual(colourFor("home-switch"), "red");
  assert.ok(!(CHOICE as readonly string[]).includes("red"));
});
