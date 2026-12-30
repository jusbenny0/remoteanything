import type { Connection } from "../link/connection.ts";
import { deviceName } from "../link/name.ts";
import type { State } from "../link/session.ts";
import { Session } from "../link/session.ts";
import { createKey, loadComputer, saveComputer } from "../link/store.ts";
import { letGo } from "./letgo.ts";
import type { Observable } from "./value.ts";

export let session: Session;

export async function startSession(): Promise<void> {
  session = new Session({
    url: `${location.protocol === "http:" ? "ws" : "wss"}://${location.host}/`,
    deviceName: await deviceName(navigator),
    computer: await loadComputer(),
    createKey,
    save: (computer) => void saveComputer(computer),
  });
  let last: Connection | null = null;
  session.subscribe(() => {
    if (session.connection === last) return;
    last = session.connection;
    // What a finger began on one connection must not go on with the next.
    letGo();
  });
  const show = () => {
    const visible = document.visibilityState === "visible";
    if (!visible) letGo();
    session.setVisible(visible);
  };
  addEventListener("blur", () => {
    letGo();
    session.connection?.release();
  });
  document.addEventListener("visibilitychange", show);
  addEventListener("pagehide", () => {
    letGo();
    session.setVisible(false);
  });
  addEventListener("pageshow", show);
  addEventListener("online", () => session.retryNow());
}

export const link: Observable<State> = {
  get: () => session.state,
  subscribe: (listener) => session.subscribe(listener),
};

/** The computer, if it is there right now. */
export const computer = (): Connection | null => session.connection;
