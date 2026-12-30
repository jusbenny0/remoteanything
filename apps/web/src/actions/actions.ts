import type { View } from "../protocol/messages.ts";
import type { Value as Given } from "../protocol/messages.ts";
import { act } from "../state/act.ts";
import { say } from "../state/notice.ts";
import { read, write } from "../state/storage.ts";
import type { Text } from "../state/text.ts";
import { Value } from "../state/value.ts";

/** One press of a remote, kept on this device to be at hand. */
export interface Action {
  name: string;
  /** Name of the remote it belongs to. */
  of: string;
  remote: string;
  control: string;
  value?: Given;
}

export const actions = new Value<readonly Action[]>(read<Action[]>("actions") ?? []);

function keep(next: readonly Action[]): void {
  actions.set(next);
  write("actions", next);
}

export const add = (action: Action): void => keep([...actions.get(), action]);
export const remove = (action: Action): void => keep(actions.get().filter((other) => other !== action));

export async function perform({ name, remote, control, value }: Action): Promise<void> {
  if (await act({ type: "remotes.run", remote, control, ...(value !== undefined && { value }) })) say(() => name);
}

/** Everything in a remote that is done with a single press. */
export function pressesOf(remote: View, text: Text): Action[] {
  const press = (name: string, control: string, value?: Given): Action => ({
    name,
    of: remote.name,
    remote: remote.id,
    control,
    ...(value !== undefined && { value }),
  });
  return remote.rows
    .flatMap((row) => row.controls)
    .flatMap((control) => {
      // What is held needs a finger that stays.
      if (control.type === "button") return control.hold ? [] : [press(control.label, control.id)];
      if (control.type === "toggle") {
        return [press(text.turnOn(control.label), control.id, true), press(text.turnOff(control.label), control.id, false)];
      }
      if (control.type !== "list") return [];
      return (control.items ?? []).map(({ value, label }) => press(`${control.label}: ${label}`, control.id, value));
    });
}
