import { useCallback, useEffect, useRef, useState } from "preact/hooks";
import type { ReplyKey, ReplyOf, Request } from "../protocol/messages.ts";
import { computer, link } from "../state/link.ts";
import { sayWhy } from "../state/notice.ts";
import { useValue } from "../state/value.ts";

/**
 * Asks when the component appears, after every reconnection, and again every
 * `every` milliseconds while the page is seen. The second value asks at once.
 * With `keep` the last answer stays until the one to a new question comes.
 */
export function useAnswer<K extends ReplyKey>(
  request: Request,
  key: K,
  { every = 0, keep = false } = {},
): [ReplyOf<K> | null, () => Promise<void>] {
  const { is } = useValue(link);
  const [answer, setAnswer] = useState<{ to: string; data: ReplyOf<K> } | null>(null);
  const question = JSON.stringify(request);
  const current = useRef(question);
  current.current = question;

  const ask = useCallback(async () => {
    try {
      const data = await computer()?.ask(JSON.parse(question) as Request, key);
      // An answer that comes after the next question is of no use.
      if (data !== undefined && current.current === question) setAnswer({ to: question, data });
    } catch (error) {
      if (current.current === question) sayWhy(error);
    }
  }, [question, key]);

  useEffect(() => {
    if (is !== "ready") return;
    void ask();
    if (!every) return;
    const timer = setInterval(() => document.visibilityState === "visible" && void ask(), every);
    return () => clearInterval(timer);
  }, [ask, is, every]);

  return [answer && (keep || answer.to === question) ? answer.data : null, ask];
}

/** Does something on the computer and tells when it did not work. */
export async function act(request: Request): Promise<boolean> {
  const connection = computer();
  if (!connection) return false;
  try {
    await connection.do(request);
    return true;
  } catch (error) {
    sayWhy(error);
    return false;
  }
}
