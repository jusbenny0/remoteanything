import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { Gestures } from "../../src/pointer/gestures.ts";

let did: string[];
let gestures: Gestures;
let frames: ((now: number) => void)[];

beforeEach(() => {
  did = [];
  frames = [];
  globalThis.requestAnimationFrame = (frame) => frames.push(frame);
  globalThis.cancelAnimationFrame = () => (frames = []);
  const note =
    (what: string) =>
    (...values: (string | number)[]) =>
      void did.push([what, ...values.map((v) => (typeof v === "number" ? Math.round(v * 100) / 100 : v))].join(" "));
  gestures = new Gestures({
    move: (x, y) => note("move")(x, y),
    scroll: note("scroll"),
    zoom: note("zoom"),
    zoomDone: note("zoomDone"),
    click: note("click"),
    press: note("press"),
    release: note("release"),
  });
});

test("one, two and three fingers tap the three buttons", () => {
  for (const [count, button] of [[1, "left"], [2, "right"], [3, "middle"]] as const) {
    did = [];
    for (let id = 0; id < count; id++) gestures.down(id, 100 + id * 60, 100, id * 20);
    for (let id = 0; id < count; id++) gestures.up(id, 100 + id * 10);
    assert.deepEqual(did, [`click ${button}`]);
  }
});

test("a tap that shakes a little is still a tap, a long one is not", () => {
  gestures.down(1, 100, 100, 0);
  gestures.move(1, 103, 102, 50);
  gestures.up(1, 100);
  assert.deepEqual(did, ["click left"]);
  did = [];
  gestures.down(1, 100, 100, 1000);
  gestures.up(1, 1300);
  assert.deepEqual(did, []);
});

test("moving neither clicks nor jumps", () => {
  gestures.down(1, 100, 100, 0);
  gestures.move(1, 106, 100, 10);
  gestures.move(1, 109, 104, 20);
  gestures.up(1, 30);
  assert.deepEqual(did, ["move 1 0", "move 3 4"]);
});

test("a quick movement in one step is not lost", () => {
  gestures.down(1, 100, 100, 0);
  gestures.move(1, 142, 100, 10);
  gestures.up(1, 20);
  assert.deepEqual(did, ["move 37 0"]);
});

test("a quick pinch does not scroll, whichever finger is reported first", () => {
  gestures.down(1, 100, 100, 0);
  gestures.down(2, 200, 100, 5);
  for (let i = 1; i <= 4; i++) {
    gestures.move(1, 100 - i * 20, 100, i * 10);
    gestures.move(2, 200 + i * 20, 100, i * 10);
  }
  gestures.up(1, 60);
  gestures.up(2, 70);
  assert.ok(did.every((line) => line.startsWith("zoom")), did.join());
  assert.ok(did.includes("zoom 1"));
});

test("a pinch with one finger still is a pinch", () => {
  gestures.down(1, 100, 100, 0);
  gestures.down(2, 200, 100, 5);
  for (let i = 1; i <= 8; i++) gestures.move(2, 200 + i * 10, 100, i * 10);
  gestures.up(1, 100);
  gestures.up(2, 110);
  assert.ok(did.length > 0 && did.every((line) => line.startsWith("zoom")), did.join());
});

test("holding still drags, and a second finger can carry on", async () => {
  gestures.down(1, 100, 100, 0);
  await new Promise((resolve) => setTimeout(resolve, 400));
  gestures.move(1, 110, 100, 410);
  gestures.down(2, 50, 50, 420);
  gestures.up(1, 430);
  gestures.move(2, 60, 50, 440);
  gestures.up(2, 450);
  assert.deepEqual(did, ["press left", "move 10 0", "move 10 0", "release left"]);
});

test("two fingers scroll, and the one that stays does not move the pointer", () => {
  gestures.down(1, 100, 100, 0);
  gestures.down(2, 160, 100, 5);
  for (let i = 1; i <= 10; i++) {
    gestures.move(1, 100, 100 + i * 4, i * 10);
    gestures.move(2, 160, 100 + i * 4, i * 10);
  }
  gestures.up(1, 400);
  gestures.move(2, 160, 200, 410);
  gestures.up(2, 420);
  const way = did.reduce((sum, line) => sum + Number(line.split(" ")[2]), 0);
  assert.ok(did.every((line) => line.startsWith("scroll 0 ")));
  assert.ok(way > 25 && way <= 40, String(way));
  assert.equal(frames.length, 0);
});

test("a quick scroll runs on until the next touch", () => {
  gestures.down(1, 100, 300, 0);
  gestures.down(2, 160, 300, 5);
  for (let i = 1; i <= 10; i++) {
    gestures.move(1, 100, 300 - i * 15, i * 10);
    gestures.move(2, 160, 300 - i * 15, i * 10);
  }
  gestures.up(1, 105);
  gestures.up(2, 106);
  did = [];
  const run = frames.pop()!;
  run(performance.now() + 16);
  assert.match(did[0]!, /^scroll 0 -/);
  assert.equal(frames.length, 1);
  gestures.down(1, 100, 100, 200);
  assert.equal(frames.length, 0);
  gestures.up(1, 210);
});

test("a pinch zooms in steps and ends", () => {
  gestures.down(1, 100, 100, 0);
  gestures.down(2, 200, 100, 5);
  for (let i = 1; i <= 12; i++) {
    gestures.move(1, 100 - i * 5, 100, i * 10);
    gestures.move(2, 200 + i * 5, 100, i * 10);
  }
  gestures.up(1, 200);
  gestures.up(2, 210);
  assert.deepEqual(did, ["zoom 1", "zoom 1", "zoomDone"]);
});

test("a touch taken away by the system lets go", async () => {
  gestures.down(1, 100, 100, 0);
  await new Promise((resolve) => setTimeout(resolve, 400));
  gestures.cancel();
  assert.deepEqual(did, ["press left", "release left"]);
  assert.equal(gestures.doing, "nothing");
});

test("a third finger joining a pinch does not undo the zoom", () => {
  gestures.down(1, 0, 0, 0);
  gestures.down(2, 100, 0, 0);
  gestures.move(1, -40, 0, 10);
  gestures.move(2, 140, 0, 10);
  gestures.down(3, 200, 0, 20);
  gestures.move(3, 201, 0, 30);
  gestures.cancel();
  assert.deepEqual(did, ["zoom 1", "zoomDone"]);
});

test("a frame timestamp before finger lift cannot reverse a fling", () => {
  gestures.down(1, 0, 0, 0);
  gestures.down(2, 100, 0, 0);
  for (const id of [1, 2]) gestures.move(id, (id - 1) * 100, 30, 10);
  for (const id of [1, 2]) gestures.move(id, (id - 1) * 100, 60, 20);
  const earlier = performance.now() - 10;
  gestures.up(1, 30);
  gestures.up(2, 30);
  frames.shift()!(earlier);
  assert.ok(did.every((event) => !event.includes(" -")));
});
