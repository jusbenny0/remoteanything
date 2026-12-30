import { session } from "./link.ts";

/** What the Android app puts into the page, see docs/WEB.md. */
interface App {
  postMessage(message: string): void;
  onmessage: ((event: { data: string }) => void) | null;
}
const { remoteAnythingApp, remoteAnythingAppHas } = globalThis as {
  remoteAnythingApp?: App;
  remoteAnythingAppHas?: readonly string[];
};

export const app = remoteAnythingApp;
export const appHas = (ability: string): boolean => app !== undefined && remoteAnythingAppHas?.includes(ability) === true;
export const tellApp = (message: { type: string; [more: string]: unknown }): void => app?.postMessage(JSON.stringify(message));

/** The app opens the page by a name that means something only inside of it. */
const isInside = location.hostname.endsWith(".remoteanything.internal");

let known: readonly string[] = [];

/** What to write down or give to others to reach this computer. */
export const reachable = (): readonly string[] => (isInside && known.length > 0 ? known : [location.host]);

/** Remembers where the computer can be reached, and lets the app do the same. */
export function followAddresses(): void {
  const tell = () => {
    const { state } = session;
    if (state.is !== "ready" || state.addresses === known) return;
    known = state.addresses;
    tellApp({ type: "addresses", list: known });
  };
  session.subscribe(tell);
  tell();
}
