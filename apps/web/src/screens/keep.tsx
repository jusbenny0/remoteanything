import { session } from "../state/link.ts";
import { useText } from "../state/text.ts";

/** Where the browser cannot guard the key, the person decides whether to store it. */
export function Keep() {
  const text = useText();
  return (
    <main class="pair">
      <h1>{text.keepTitle}</h1>
      <p>{text.keepWhy}</p>
      <button type="button" class="button main" onClick={() => session.keep(false)}>
        {text.keepNot}
      </button>
      <button type="button" class="button" onClick={() => session.keep(true)}>
        {text.keepYes}
      </button>
    </main>
  );
}
