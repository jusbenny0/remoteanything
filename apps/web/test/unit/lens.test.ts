import assert from "node:assert/strict";
import { test } from "node:test";
import { Lens } from "../../src/screen/lens.ts";

function lens(): Lens {
  const lens = new Lens();
  lens.fit({ width: 400, height: 800 }, { width: 1600, height: 900 });
  return lens;
}
const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is not ${b}`);

test("the whole picture lies in the middle", () => {
  assert.deepEqual(lens().box, { width: 400, height: 225, left: 0, top: 287.5 });
  assert.deepEqual(lens().at({ x: 200, y: 400 }), { x: 0.5, y: 0.5 });
  assert.equal(lens().at({ x: 200, y: 100 }), null);
  assert.deepEqual(lens().near({ x: -5, y: 100 }), { x: 0, y: 0 });
});

test("what is between the fingers stays there", () => {
  const near1 = lens();
  const place = { x: 120, y: 400 };
  const spot = near1.at(place)!;
  near1.magnify(4, place);
  near(near1.at(place)!.x, spot.x);
  near(near1.at(place)!.y, spot.y);
});

test("no empty room appears beside a picture that fills the view", () => {
  const close = lens();
  close.magnify(5, { x: 0, y: 400 });
  close.pan(1000, 1000);
  near(close.box.left, 0);
  near(close.box.top, 0);
  close.pan(-9000, -9000);
  near(close.box.left + close.box.width, 400);
  near(close.box.top + close.box.height, 800);
  close.magnify(0.01, { x: 30, y: 30 });
  assert.equal(close.zoom, 1);
  near(close.box.left, 0);
  near(close.box.top, 287.5);
});
