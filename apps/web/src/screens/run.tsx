import { useEffect, useState } from "preact/hooks";
import { useText } from "../state/text.ts";
import { tick } from "../ui/feel.ts";

/** The secret of `#run?s=…`; anything else is `null`. */
export function parseRun(fragment: string): string | null {
  const [route, query] = fragment.replace(/^#/, "").split("?", 2);
  return route === "run" ? new URLSearchParams(query).get("s") : null;
}

type State = "asking" | "ready" | "pressing" | "done" | "failed" | "gone" | "unreachable";

/** What somebody sees who opened a link: one button, and nothing else of the computer. */
export function Run({ secret }: { secret: string }) {
  const text = useText();
  const [name, setName] = useState("");
  const [state, setState] = useState<State>("asking");
  const send = async (press: boolean) => {
    setState(press ? "pressing" : "asking");
    try {
      const response = await fetch("/run", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ secret, ...(press && { press }) }),
      });
      if (response.status === 404) return setState("gone");
      if (!response.ok) return setState("failed");
      const answer = (await response.json()) as { name: string };
      setName(answer.name);
      // So that a shortcut on the home screen gets the right name.
      document.title = answer.name;
      setState(press ? "done" : "ready");
    } catch {
      setState("unreachable");
    }
  };
  useEffect(() => void send(false), []);
  const problem = { gone: text.linkGone, failed: text.failed, unreachable: text.pairUnreachable }[state as "gone"];
  return (
    <main class="pair">
      <p role="status">{problem ?? (state === "done" ? text.done : "")}</p>
      {name && state !== "gone" && (
        <button
          type="button"
          class="run"
          aria-busy={state === "pressing"}
          onPointerDown={() => tick()}
          onClick={() => state !== "pressing" && void send(true)}
        >
          {name}
        </button>
      )}
      {!name && state === "unreachable" && (
        <button type="button" class="button" onClick={() => void send(false)}>
          {text.tryNow}
        </button>
      )}
    </main>
  );
}
