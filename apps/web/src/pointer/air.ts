/** Turning in degrees per second and what is felt as weight, in the axes of the device. */
export interface Turn {
  /** Around the axes x, y and z. */
  rate: readonly [number, number, number];
  gravity: readonly [number, number, number];
  /** How the page is turned on the device, in degrees. */
  angle: number;
}

/** A hand that wants to be still is not. */
const STILL = 0.6;
/** After a gap in the reports nobody knows what happened, in ms. */
const LONGEST = 50;

/**
 * Where a phone that is held like a pointing stick goes, in degrees per second
 * to the right and down. It works however the phone is tilted.
 */
export function pointing({ rate, gravity, angle }: Turn): [number, number] {
  const weight = Math.hypot(...gravity);
  if (weight === 0) return [0, 0];
  const turned = (angle * Math.PI) / 180;
  const aside = rate[0] * gravity[0] + rate[1] * gravity[1] + rate[2] * gravity[2];
  const lift = rate[0] * Math.cos(turned) - rate[1] * Math.sin(turned);
  const steady = (speed: number) => (Math.abs(speed) < STILL ? 0 : speed);
  return [steady(-aside / weight) || 0, steady(-lift) || 0];
}

type Asking = { requestPermission?: () => Promise<"granted" | "denied"> };

/** Phones have it, though browsers give it only to pages they trust. */
export const canPoint = "DeviceMotionEvent" in globalThis && matchMedia("(pointer: coarse)").matches;

/** Safari asks the person, and only right after a touch. */
export async function mayPoint(): Promise<boolean> {
  const { requestPermission } = DeviceMotionEvent as unknown as Asking;
  if (!requestPermission) return true;
  return requestPermission.call(DeviceMotionEvent).then((answer) => answer === "granted", () => false);
}

/** Follows the phone until the result is called. */
export function follow(move: (right: number, down: number) => void): () => void {
  let before: number | null = null;
  const felt = (event: DeviceMotionEvent) => {
    const { rotationRate: turn, accelerationIncludingGravity: pull } = event;
    // Browsers do not agree on the unit of `interval`.
    const passed = before === null ? 0 : Math.min(LONGEST, event.timeStamp - before) / 1_000;
    before = event.timeStamp;
    if (!turn || !pull) return;
    const [right, down] = pointing({
      rate: [turn.beta ?? 0, turn.gamma ?? 0, turn.alpha ?? 0],
      gravity: [pull.x ?? 0, pull.y ?? 0, pull.z ?? 0],
      angle: screen.orientation?.angle ?? 0,
    });
    if (right || down) move(right * passed, down * passed);
  };
  addEventListener("devicemotion", felt);
  return () => removeEventListener("devicemotion", felt);
}
