import type { Connection } from "../link/connection.ts";
import type { State } from "../link/session.ts";
import { Session } from "../link/session.ts";
import { createKey, loadComputer, saveComputer } from "../link/store.ts";
import { letGo } from "./letgo.ts";
import type { Observable } from "./value.ts";

export let session: Session;

export async function startSession(): Promise<void> {
  session = new Session({
    url: `${location.protocol === "http:" ? "ws" : "wss"}://${location.host}/`,
    deviceName: deviceName(),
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

/** What the computer calls this device when it asks whether to let it in. */
function deviceName(): string {
  const agent = navigator.userAgent;
  const system = /iPhone|iPad|Android|Windows|Mac OS X|Linux/.exec(agent)?.[0] ?? "Browser";
  const browser = /Firefox|FxiOS|SamsungBrowser|Edg|OPR|CriOS|Chrome|Safari/.exec(agent)?.[0];
  const names: Record<string, string> = {
    "Mac OS X": "Mac",
    FxiOS: "Firefox",
    SamsungBrowser: "Samsung Internet",
    Edg: "Edge",
    OPR: "Opera",
    CriOS: "Chrome",
  };
  return [system, browser].map((name) => (name && names[name]) || name).filter(Boolean).join(", ");
}
