import type { State } from "../link/session.ts";
import { link, session } from "../state/link.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";

/** Everything that has to happen before there is a computer to control. */
export function Pair() {
  const text = useText();
  const state = useValue(link);

  if (state.is === "outdated") {
    return (
      <main class="pair">
        <h1>{text.outdated}</h1>
        <button type="button" class="button main" onClick={() => location.reload()}>
          {text.reload}
        </button>
      </main>
    );
  }
  if (state.is === "pairing") {
    const { code, compare } = state;
    return (
      <main class="pair" aria-live="polite">
        <h1>{!code ? text.pairWait : compare ? text.pairCompare : text.pairType}</h1>
        {code && <p class="pair-code">{`${code.slice(0, 3)} ${code.slice(3)}`}</p>}
      </main>
    );
  }

  const problem = problemOf(state);
  return (
    <main class="pair">
      {problem && (
        <p class="pair-problem" role="alert">
          {problem}
        </p>
      )}
      <img class="pair-icon" src="icon.svg" alt="" />
      <h1>{text.pairTitle}</h1>
      <div class="group">
        <p>
          {text.pairRun} <code>ractl pair</code> {text.pairScan}
        </p>
        <p>
          {text.pairOr} <code>ractl pair --pin</code>
        </p>
      </div>
      <button type="button" class="button" onClick={() => void session.pair(null)}>
        {text.pairByCode}
      </button>
    </main>
  );

  function problemOf(state: State): string | null {
    if (state.is === "revoked") return text.revoked;
    if (state.is === "replaced") return text.replaced(state.name);
    if (state.is !== "pairing-failed") return null;
    return {
      closed: text.pairClosed,
      rejected: text.pairRejected,
      unreachable: text.pairUnreachable,
      blocked: text.pairBlocked,
      version: text.pairOld,
    }[state.reason];
  }
}
