import { useEffect, useState } from "preact/hooks";
import { dropUnchanged, forgetDraft } from "../editor/draft.ts";
import type { Remote } from "../protocol/messages.ts";
import { act } from "../state/act.ts";
import { computer } from "../state/link.ts";
import { forget, go, place, remember } from "../state/route.ts";
import { read, write } from "../state/storage.ts";
import { refresh } from "./catalogue.ts";

const saved = new Set(read<string[]>("saved") ?? []);

/** Whether it was saved from here. While it waits for the computer nothing else leads to it. */
export const isFromHere = (id: string): boolean => saved.has(id);

export function rememberSaved(id: string): void {
  write("saved", [...saved.add(id)]);
  remember(`remote/${id}`);
}

const leaveEditor = (): void => {
  if (!/^edit\b/.test(place.get())) dropUnchanged();
};
leaveEditor();
place.subscribe(leaveEditor);

/** Its definition, if this device may still change it. */
export function useDraft(id: string): Remote | null {
  const [remote, setRemote] = useState<Remote | null>(null);
  useEffect(() => {
    // Refused for all remotes of others, which is no news for anybody.
    computer()?.ask({ type: "remotes.draft", remote: id }, "draft").then(setRemote, () => {});
  }, [id]);
  return remote;
}

export async function removeOwn(id: string): Promise<void> {
  if (!(await act({ type: "remotes.remove", remote: id }))) return;
  saved.delete(id);
  write("saved", [...saved]);
  forgetDraft(id);
  forget(`remote/${id}`);
  await refresh();
  go("remotes");
}
