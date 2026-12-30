import type { CatalogueEntry } from "../protocol/messages.ts";
import { Refused } from "../protocol/messages.ts";
import type { Connection } from "../link/connection.ts";
import { computer, session } from "../state/link.ts";
import { say, sayWhy } from "../state/notice.ts";
import { leave, place, visit } from "../state/route.ts";
import { read, write } from "../state/storage.ts";
import { Value } from "../state/value.ts";
import { refresh } from "./catalogue.ts";

/** `decided`: a person at the computer turned it on or off, which no device can change. */
type Entry = CatalogueEntry & { decided?: boolean };

/** What comes with the agent. */
export const ready = new Value<Entry[]>(read<Entry[]>("ready") ?? []);

/** What became known on a connection after its start, when it said whether it has them. */
let later: { connection: Connection; on: boolean } | null = null;

export const hasReady = (): boolean => (later && later.connection === computer() ? later.on : session.has("catalogue"));

/** Long enough for any network in use, and short enough for a finger that waits. */
const SOON = 1_000;

/** Whether they are there now. Somebody may have allowed them since the connection began. */
export async function findReady(): Promise<boolean> {
  const connection = computer();
  if (hasReady() || !connection) return hasReady();
  try {
    const late = new Promise<null>((resolve) => setTimeout(() => resolve(null), SOON));
    const list = await Promise.race([connection.ask({ type: "catalogue.list" }, "catalogue"), late]);
    if (!list) return false;
    later = { connection, on: true };
    ready.set(list);
    write("ready", list);
    return true;
  } catch {
    // Off, or an agent that does not know them.
    return false;
  }
}

export async function refreshReady(): Promise<void> {
  const connection = computer();
  if (!connection) return;
  if (!hasReady() && !(await findReady())) {
    if (place.get() === "remotes/ready") leave();
    return;
  }
  try {
    const list = await connection.ask({ type: "catalogue.list" }, "catalogue");
    ready.set(list);
    write("ready", list);
  } catch (error) {
    if (!(error instanceof Refused)) return;
    // Nothing here would work any more.
    if (error.code === "unavailable") {
      later = { connection, on: false };
      say((text) => text.readyOff);
    } else sayWhy(error);
    if (place.get() === "remotes/ready") leave();
  }
}

/** Shows what the computer has afterwards, so that a refusal leaves what was there. */
export async function setReady(remote: string, on: boolean): Promise<void> {
  let failure: unknown = null;
  try {
    await computer()?.do({ type: on ? "catalogue.enable" : "catalogue.disable", remote });
  } catch (error) {
    failure = error;
  }
  await Promise.all([refreshReady(), refresh()]);
  if (!(failure instanceof Refused)) return;
  const { code } = failure;
  // The list has said that already.
  if (code === "unavailable" && !hasReady()) return;
  if (/^(not_approved|forbidden)$/.test(code) && ready.get().find(({ id }) => id === remote)?.decided) {
    return say((text) => (on ? text.decidedOff : text.decidedOn));
  }
  if (code !== "not_approved") return sayWhy(failure);
  // Its own page says what to do on the computer, and becomes the remote after that.
  if (place.get() === "remotes/ready") visit(`remote/${remote}`);
}
