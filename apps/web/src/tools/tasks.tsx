import { useState } from "preact/hooks";
import type { ReplyOf } from "../protocol/messages.ts";
import { useText } from "../state/text.ts";
import { Row, Search } from "../ui/list.tsx";
import { act } from "../state/act.ts";
import { useAnswer } from "./answer.ts";
import { percent, sizeOf } from "./units.ts";

type Known = ReplyOf<"processes">;
const EVERY = 2_000;

export function Tasks() {
  const text = useText();
  const [query, setQuery] = useState("");
  const [now, refresh] = useAnswer(
    { type: "processes.list", ...(query && { search: query }) },
    "processes",
    { every: EVERY, keep: true },
  );
  const [by, setBy] = useState<"cpu" | "memory">("cpu");
  /** While one is open the list stands still, so that nothing slips under the finger. */
  const [open, setOpen] = useState<{ id: string; list: Known } | null>(null);
  const known = open?.list ?? now;
  if (!known) return null;
  const found = [...known.processes].sort((a, b) => b[by] - a[by]);
  const end = async (process: string, force: boolean) => {
    setOpen(null);
    await act({ type: "processes.end", process, force });
    void refresh();
  };
  return (
    <div class="tool">
      <div class="list-page bare calm">
        <Search value={query} onChange={setQuery} />
        <ul class="list">
          {found.map(({ id, name, cpu, memory, can_end: canEnd }) => {
            const isOpen = open?.id === id;
            return (
              <Row
                key={id}
                name={name}
                open={canEnd ? isOpen : undefined}
                onPress={canEnd ? () => setOpen(isOpen ? null : { id, list: known }) : undefined}
              >
                {isOpen ? (
                  <span class="list-actions">
                    <button type="button" class="button" onClick={() => void end(id, false)}>
                      {text.end}
                    </button>
                    <button type="button" class="button danger" onClick={() => void end(id, true)}>
                      {text.kill}
                    </button>
                  </span>
                ) : (
                  <span class="list-number">{by === "cpu" ? percent(cpu) : sizeOf(memory)}</span>
                )}
              </Row>
            );
          })}
        </ul>
        {found.length === 0 && <p class="nothing">{text.nothingFound}</p>}
      </div>
      <div class="tool-foot">
        <div class="tool-keys joined">
          <button type="button" class="control" aria-pressed={by === "cpu"} onClick={() => setBy("cpu")}>
            {text.processor} {percent(known.cpu)}
          </button>
          <button type="button" class="control" aria-pressed={by === "memory"} onClick={() => setBy("memory")}>
            {text.memory} {percent(known.memory_used / known.memory_total)}
          </button>
        </div>
      </div>
    </div>
  );
}
