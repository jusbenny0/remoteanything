import { read, write } from "./storage.ts";
import { Value } from "./value.ts";

/** Another computer with an agent. It serves its own page, so this is only the way there. */
export interface Neighbour {
  name: string;
  /** `host:port` */
  address: string;
}

export const neighbours = new Value<readonly Neighbour[]>(read<Neighbour[]>("computers") ?? []);

export function setNeighbours(next: readonly Neighbour[]): void {
  neighbours.set(next);
  write("computers", next);
}

const PORT = "9797";

/** `host:port` from whatever a person writes or copies; `null` if there is no computer in it. */
export function addressOf(written: string): string | null {
  const host = written.trim().replace(/^https?:\/\//i, "").replace(/[/?#].*$/, "");
  if (!host || /[\s@\\]/.test(host)) return null;
  try {
    const { hostname, port } = new URL(`https://${host}`);
    // `URL` leaves out the usual port, which somebody may really have meant.
    return `${hostname}:${port || (/:443$/.test(host) ? "443" : PORT)}`;
  } catch {
    return null;
  }
}

/** `02:00:00:00:00:01` from any usual way of writing it. */
export function macOf(written: string): string | null {
  const digits = written.replace(/[\s:.-]/g, "").toLowerCase();
  return /^[0-9a-f]{12}$/.test(digits) ? digits.match(/../g)!.join(":") : null;
}
