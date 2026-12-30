import type { Request, RemoteSummary } from "../protocol/messages.ts";
import { computer, session } from "../state/link.ts";
import { sayWhy } from "../state/notice.ts";
import { read, write } from "../state/storage.ts";
import { Value } from "../state/value.ts";
import { refresh } from "./catalogue.ts";

/** A remote that comes with the agent. */
export interface Ready extends Pick<RemoteSummary, "id" | "name" | "description" | "translations"> {
  on: boolean;
  missing_programs?: string[];
}

/*
 * The agent does not have these messages yet. Whatever they will look like, only this file knows.
 */
const FEATURE = "catalogue";
const list = { type: "catalogue.list" } as unknown as Request;
const turn = (remote: string, on: boolean) => ({ type: on ? "catalogue.enable" : "catalogue.disable", remote }) as unknown as Request;

export const hasReady = (): boolean => session.has(FEATURE as never);

export const ready = new Value<Ready[]>(read<Ready[]>("ready") ?? []);

export async function refreshReady(): Promise<void> {
  try {
    const answer = await computer()?.askAny(list);
    if (!answer) return;
    ready.set((answer.catalogue as Ready[] | undefined) ?? []);
    write("ready", ready.get());
  } catch (error) {
    sayWhy(error);
  }
}

/** Shows what the computer has afterwards, so that a refusal leaves what was there. */
export async function setReady(id: string, on: boolean): Promise<void> {
  try {
    await computer()?.do(turn(id, on));
  } catch (error) {
    sayWhy(error);
  }
  await Promise.all([refreshReady(), refresh()]);
}
