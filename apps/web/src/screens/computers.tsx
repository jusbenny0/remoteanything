import { useState } from "preact/hooks";
import { act } from "../state/act.ts";
import { addressOf, macOf, neighbours, setNeighbours } from "../state/computers.ts";
import { link, session } from "../state/link.ts";
import { say } from "../state/notice.ts";
import { open } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { useStatus } from "../state/update.ts";
import { useValue } from "../state/value.ts";
import { useAnswer } from "../tools/answer.ts";
import { Icon } from "../ui/icon.tsx";
import { AddRow, Row } from "../ui/list.tsx";

/** This computer, the way to others, and those that it can wake. */
export function Computers() {
  const { is } = useValue(link);
  const canWake = is === "ready" && session.has("wake") && session.allows("wake");
  const [wake, refresh] = useAnswer({ type: "wake.list" }, "wake", { isOn: canWake });
  // One list with and without them, so that what is being written outlives a gap in the connection.
  return <List wakes={canWake ? { machines: wake?.machines ?? [], refresh } : undefined} />;
}

interface Wakes {
  machines: readonly { id: string; name: string; mac: string }[];
  refresh(): Promise<void>;
}

function List({ wakes }: { wakes: Wakes | undefined }) {
  const text = useText();
  const { is } = useValue(link);
  const status = useStatus();
  const known = useValue(neighbours);
  const [isOpen, setOpen] = useState<string | null>(null);
  const [isAdding, setAdding] = useState(false);
  const machines = wakes?.machines ?? [];
  // The same name in both lists is the same computer.
  const names = [...new Set([...known, ...machines].map(({ name }) => name))].sort((a, b) => a.localeCompare(b));
  const drop = async (name: string) => {
    setNeighbours(known.filter((each) => each.name !== name));
    for (const { id } of machines.filter((each) => each.name === name)) await act({ type: "wake.remove", machine: id });
    await wakes?.refresh();
  };
  return (
    <div class="list-page bare calm">
      <ul class="list">
        <Row
          name={session.computer?.name ?? text.computer}
          note={status}
          picture={
            <span class={is === "ready" ? "list-check" : "list-picture"}>
              <Icon name={is === "ready" ? "check" : "computer"} />
            </span>
          }
          onPress={() => open("computer")}
        />
        {names.map((name) => {
          const address = known.find((each) => each.name === name)?.address;
          const machine = machines.find((each) => each.name === name);
          return (
            <Row
              key={name}
              name={name}
              note={address}
              picture={
                <span class="list-picture">
                  <Icon name="computer" />
                </span>
              }
              onPress={address ? () => location.assign(`https://${address}/`) : undefined}
            >
              <button
                type="button"
                class="round"
                aria-label={text.change(name)}
                aria-expanded={isOpen === name}
                onClick={() => setOpen(isOpen === name ? null : name)}
              >
                <Icon name="edit" />
              </button>
              {isOpen === name && (
                <span class="list-actions below">
                  {machine && (
                    <button
                      type="button"
                      class="button"
                      onClick={async () => {
                        if (await act({ type: "wake.send", machine: machine.id })) say((text) => text.woken(name));
                      }}
                    >
                      {text.wake}
                    </button>
                  )}
                  <button type="button" class="button danger" onClick={() => void drop(name)}>
                    {text.remove}
                  </button>
                </span>
              )}
            </Row>
          );
        })}
        {!isAdding && <AddRow name={text.add} onPress={() => setAdding(true)} />}
      </ul>
      {isAdding && <Add taken={names} wakes={wakes} done={() => setAdding(false)} />}
    </div>
  );
}

function Add({ taken, wakes, done }: { taken: string[]; wakes: Wakes | undefined; done(): void }) {
  const text = useText();
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [mac, setMac] = useState("");
  const where = addressOf(address);
  const card = macOf(mac);
  const isRight = (!address || where) && (!mac || card) && (where || card);
  const save = async () => {
    const called = name.trim() || where?.replace(/:\d+$/, "") || card!;
    if (where) setNeighbours([...neighbours.get().filter((each) => each.name !== called), { name: called, address: where }]);
    if (card && !(await act({ type: "wake.add", name: called, mac: card }))) return;
    await wakes?.refresh();
    done();
  };
  return (
    <form
      class="fields"
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <div class="group">
        <Field label={text.name} value={name} onChange={setName} names={taken} />
        <Field label={text.address} value={address} onChange={setAddress} isWrong={address !== "" && !where} />
        {wakes && <Field label={text.mac} value={mac} onChange={setMac} isWrong={mac !== "" && !card} />}
      </div>
      <div class="tool-keys">
        <button type="button" class="control" onClick={done}>
          {text.cancel}
        </button>
        <button type="submit" class="control primary" disabled={!isRight}>
          {text.save}
        </button>
      </div>
    </form>
  );
}

interface FieldProps {
  label: string;
  value: string;
  onChange(value: string): void;
  isWrong?: boolean;
  names?: string[];
}

function Field({ label, value, onChange, isWrong = false, names }: FieldProps) {
  return (
    <label class="row">
      <span>{label}</span>
      <input
        type="text"
        autocapitalize="off"
        autocomplete="off"
        spellcheck={false}
        list={names?.length ? "names" : undefined}
        aria-invalid={isWrong}
        value={value}
        onInput={(event) => onChange(event.currentTarget.value)}
      />
      {names && names.length > 0 && (
        <datalist id="names">
          {names.map((name) => (
            <option key={name} value={name} />
          ))}
        </datalist>
      )}
    </label>
  );
}
