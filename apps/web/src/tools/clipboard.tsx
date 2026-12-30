import { useState } from "preact/hooks";
import { copy } from "../actions/share.ts";
import { say } from "../state/notice.ts";
import { useText } from "../state/text.ts";
import { Sign } from "../ui/sign.tsx";
import { act } from "../state/act.ts";
import { useAnswer } from "./answer.ts";

/** Shows the clipboard of the computer. What is written over it can be sent back. */
export function ClipboardTool() {
  const text = useText();
  const [clipboard, refresh] = useAnswer({ type: "clipboard.get" }, "clipboard");
  const [draft, setDraft] = useState<string | null>(null);
  if (!clipboard) return null;
  const empty = clipboard.too_long ? text.clipboardLong : text.clipboardEmpty;
  const shown = draft ?? clipboard.text ?? "";
  const send = async () => {
    if (!(await act({ type: "clipboard.set", text: shown }))) return;
    await refresh();
    setDraft(null);
    say((text) => text.sent);
  };
  return (
    <div class="tool">
      <textarea
        class="clipboard"
        aria-label={text.tools.clipboard}
        placeholder={empty}
        value={shown}
        onInput={(event) => setDraft(event.currentTarget.value)}
      />
      <div class="tool-foot">
        <div class="tool-keys">
          <button
            type="button"
            class="control"
            disabled={!shown}
            onClick={async () => say((await copy(shown)) ? (text) => text.copied : (text) => text.failed)}
          >
            <Sign icon="phone" label={text.copyHere} />
          </button>
          <button type="button" class="control" disabled={draft === null} onClick={() => void send()}>
            <Sign icon="computer" label={text.sendThere} />
          </button>
        </div>
      </div>
    </div>
  );
}
