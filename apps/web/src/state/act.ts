import type { ReplyKey, Request, Topic } from "../protocol/messages.ts";
import { feed } from "./feed.ts";
import { computer } from "./link.ts";
import { say, sayWhy } from "./notice.ts";

/** Does something on the computer and tells when it did not work. */
export async function act(request: Request): Promise<boolean> {
  const connection = computer();
  if (!connection) {
    say((text) => text.notConnected);
    return false;
  }
  try {
    await connection.do(request);
    return true;
  } catch (error) {
    sayWhy(error);
    return false;
  }
}

/** For sliders: shows what the computer answers, so a refusal leaves what was there. */
export async function set(request: Request, key: ReplyKey, topic: Topic): Promise<void> {
  try {
    const data = await computer()?.ask(request, key);
    if (data !== undefined) feed.expect(topic, data as never);
  } catch (error) {
    sayWhy(error);
  }
}
