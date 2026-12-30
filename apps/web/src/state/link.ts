import type { Connection } from "../link/connection.ts";
import type { State } from "../link/session.ts";
import { Session } from "../link/session.ts";
import { loadComputer, saveComputer } from "../link/store.ts";
import type { Observable } from "./value.ts";

export let session: Session;

export async function startSession(): Promise<void> {
  session = new Session({
    url: `${location.protocol === "http:" ? "ws" : "wss"}://${location.host}/`,
    deviceName: deviceName(),
    computer: await loadComputer(),
    save: (computer) => void saveComputer(computer),
  });
  const show = () => session.setVisible(document.visibilityState === "visible");
  document.addEventListener("visibilitychange", show);
  addEventListener("pagehide", () => session.setVisible(false));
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
