import assert from "node:assert/strict";
import { test } from "node:test";
import { Presses } from "../../src/media/presses.ts";

/** The volume as a slow computer sees it. `answer` ends the change that is on its way. */
function computer() {
  const sent: number[] = [];
  let answer = () => {};
  const clock = { now: 0 };
  const presses = new Presses((delta) => {
    sent.push(delta);
    return new Promise<void>((resolve) => (answer = resolve));
  }, () => clock.now);
  return { sent, clock, presses, answer: async () => (answer(), await new Promise(setImmediate)) };
}

test("a press is one step", () => {
  const { sent, presses } = computer();
  presses.press(-1, false);
  assert.deepEqual(sent, [-0.05]);
});

test("presses during a slow answer add up", async () => {
  const { sent, presses, answer } = computer();
  for (let i = 0; i < 4; i++) presses.press(1, false);
  assert.deepEqual(sent, [0.05]);
  await answer();
  assert.deepEqual(sent, [0.05, 0.15]);
  await answer();
  assert.equal(sent.length, 2);
});

test("holding does not pile up and ends with the finger", async () => {
  const { sent, clock, presses, answer } = computer();
  presses.press(1, false);
  for (clock.now = 400; clock.now < 900; clock.now += 50) presses.press(1, true);
  await answer();
  assert.deepEqual(sent, [0.05]);
});

test("holding sends at most one change in 80 ms", async () => {
  const { sent, clock, presses, answer } = computer();
  presses.press(1, false);
  await answer();
  for (clock.now = 400; clock.now < 1400; clock.now += 10) {
    presses.press(1, true);
    await answer();
  }
  assert.equal(sent.length, 1 + 13);
  assert.ok(sent.slice(1).every((delta) => delta === 0.02));
});

test("a refusal does not stop the next press", async () => {
  let tries = 0;
  const presses = new Presses(async () => void tries++);
  presses.press(1, false);
  await new Promise(setImmediate);
  presses.press(1, false);
  assert.equal(tries, 2);
});
