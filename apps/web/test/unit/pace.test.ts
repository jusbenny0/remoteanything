import assert from "node:assert/strict";
import { test } from "node:test";
import { Gestures } from "../../src/pointer/gestures.ts";
import { gain } from "../../src/pointer/pace.ts";
import { complete } from "../../src/state/settings.ts";

/** How far the pointer goes when a finger crosses `way` pixels in `time`, as it does it: slow, fast, slow. */
function stroke(way: number, time: number, every: number, at = (part: number) => (1 - Math.cos(Math.PI * part)) / 2): number {
  let went = 0;
  const { pointerSpeed } = complete(null);
  const gestures = new Gestures({
    move: (dx, _, speed) => (went += dx * pointerSpeed * gain(speed)),
    scroll: () => {},
    click: () => {},
    press: () => {},
    release: () => {},
  });
  gestures.down(1, 0, 0, 1000);
  for (let now = every; now <= time; now += every) gestures.move(1, way * at(now / time), 0, 1000 + now);
  gestures.up(1, 1000 + time);
  return went;
}

test("a flick or two cross a large screen", () => {
  for (const every of [4, 8, 16]) {
    assert.ok(stroke(300, 144, every) > 2560 / 2, `${every} ms: ${stroke(300, 144, every)}`);
    assert.ok(stroke(350, 112, every) > 2000, `${every} ms: ${stroke(350, 112, every)}`);
  }
});

test("a slow finger is as exact as it was", () => {
  // 40 pixels in two seconds; it used to be 1.4 for each.
  const went = stroke(45, 2000, 16);
  assert.ok(went > 40 * 1.3 && went < 40 * 1.6, `${went}`);
});

test("how often the screen reports does not matter", () => {
  for (const [way, time] of [[300, 144], [200, 480], [60, 960]] as const) {
    const [often, seldom] = [stroke(way, time, 4), stroke(way, time, 16)];
    assert.ok(Math.abs(often / seldom - 1) < 0.06, `${way} in ${time}: ${often} and ${seldom}`);
  }
});

test("reports with the same time count together, and a new touch begins slowly", () => {
  const speeds: number[] = [];
  const gestures = new Gestures({
    move: (_, __, speed) => speeds.push(speed),
    scroll: () => {},
    click: () => {},
    press: () => {},
    release: () => {},
  });
  gestures.down(1, 0, 0, 0);
  for (let i = 1; i <= 20; i++) gestures.move(1, i * 10, 0, Math.ceil(i / 2) * 10);
  assert.ok(speeds.every((speed) => speed <= 2), speeds.join());
  assert.ok(speeds.at(-1)! > 1.8);
  gestures.up(1, 101);
  gestures.down(1, 0, 0, 110);
  gestures.move(1, 6, 0, 210);
  assert.ok(speeds.at(-1)! < 0.1);
});

test("whoever never chose a speed gets the new one, a chosen one stays", () => {
  const { pointerSpeed, airSpeed } = complete(null);
  assert.ok(pointerSpeed > 1.4);
  assert.equal(airSpeed, 1.4);
  const old = { vibration: false, scrollSpeed: 1 };
  assert.deepEqual(complete({ ...old, pointerSpeed: 1.4 }), { ...complete(null), ...old });
  const chosen = complete({ ...old, pointerSpeed: 2.6 });
  assert.equal(chosen.pointerSpeed, 2.6);
  assert.equal(chosen.airSpeed, 2.6);
  // Chosen since then, it is no longer the old one.
  const again = { ...complete(null), pointerSpeed: 1.4, airSpeed: 0.98 };
  assert.deepEqual(complete(again), again);
});
