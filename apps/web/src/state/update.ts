import type { Connection } from "../link/connection.ts";
import type { Update } from "../protocol/messages.ts";
import { Refused } from "../protocol/messages.ts";
import { link, session } from "./link.ts";
import { say, sayWhy } from "./notice.ts";
import { isLater } from "./release.ts";
import { place } from "./route.ts";
import type { Text } from "./text.ts";
import { useText } from "./text.ts";
import { useValue, Value } from "./value.ts";

/** What the computer says about its version. `null` until then, and if it does not look for others. */
export const update = new Value<Update | null>(null);
/** What goes on. The agent does not tell how far it is, only that the connection ends when it installs. */
export const updating = new Value<"downloading" | "installing" | null>(null);

const ASK_EVERY = 1_500;
/** After this long the computer is not away because of the update. */
const GONE = 120_000;
/** An agent that came back as the old one tells the reason only a few seconds later. */
const SETTLES = 20_000;
/** How soon the page notices that nothing would be lost any more. */
const LOOKS_EVERY = 500;
const RENEWED = "renewed";

/** The version that this page belongs to. */
let own: string | undefined;
let connection: Connection | null = null;
let timer: ReturnType<typeof setInterval> | undefined;
let renewal: ReturnType<typeof setTimeout> | undefined;
let isAsking = false;
let wasAway = false;
let lostAt = 0;
let backAt = 0;

function follow(): void {
  // It does not go back to downloading after a short gap.
  if (updating.get()) return;
  updating.set("downloading");
  wasAway = false;
  backAt = 0;
  timer = setInterval(() => {
    if (connection) void ask();
    else if (performance.now() - lostAt > GONE) end();
  }, ASK_EVERY);
}

function end(): void {
  clearInterval(timer);
  updating.set(null);
}

async function ask(): Promise<void> {
  if (isAsking || !connection || !session.has("update")) return;
  isAsking = true;
  try {
    take(await connection.ask({ type: "update.get" }, "update"));
  } catch {
    // The next connection asks again.
  } finally {
    isAsking = false;
  }
}

function take(now: Update): void {
  own ??= now.version;
  update.set(now);
  if (now.version !== own) {
    end();
    return renew();
  }
  if (now.installing) {
    backAt = 0;
    return follow();
  }
  if (!updating.get()) return;
  if (!now.failed && wasAway) {
    backAt ||= performance.now();
    if (performance.now() - backAt < SETTLES) return;
  }
  end();
  if (now.failed) {
    // The settings show it for as long as it is true.
    if (place.get() !== "settings") say((text) => text.updateFailed.other);
  } else say((text) => (now.available ? text.updateStopped : text.upToDate));
}

/** Whether something here would be lost: a text on its way or half written, a file, a remote that is being written. */
function isBusy(): boolean {
  if (/^(keyboard|edit|remote\/|own\/(files|clipboard|screen))/.test(place.get())) return true;
  const fields = document.querySelectorAll<HTMLInputElement>("textarea, input:not([type=checkbox], [type=radio], [type=range])");
  return [...fields].some((field) => field.value !== "" || field === document.activeElement);
}

/** The page of the version before gives way to the one that the computer serves now. */
function renew(): void {
  clearTimeout(renewal);
  const now = update.get();
  if (session.state.is !== "outdated" && !(connection && now && now.version !== own)) return;
  const known = session.computer;
  // Who does not store the key would have to pair again.
  if (!known || !(known.key.isGuarded || known.keep)) return;
  if (isBusy()) {
    renewal = setTimeout(renew, LOOKS_EVERY);
    return;
  }
  if (now && own && isLater(now.version, own)) {
    try {
      sessionStorage.setItem(RENEWED, now.version);
    } catch {
      // Then it says nothing about it.
    }
  }
  location.reload();
}

export async function install(): Promise<void> {
  if (!connection) return say((text) => text.notConnected);
  follow();
  try {
    take(await connection.ask({ type: "update.install" }, "update"));
  } catch (error) {
    // Without an answer it may have begun all the same.
    if (!(error instanceof Refused)) return;
    end();
    sayWhy(error);
    void ask();
  }
}

export function startUpdates(): void {
  try {
    const version = sessionStorage.getItem(RENEWED);
    sessionStorage.removeItem(RENEWED);
    if (version) say((text) => text.updated(version));
  } catch {
    // A browser that stores nothing.
  }
  session.subscribe(() => {
    // The new version speaks another protocol, and has the page for it.
    if (session.state.is === "outdated" && updating.get()) {
      end();
      return renew();
    }
    if (session.connection === connection) return;
    connection = session.connection;
    if (!connection) {
      wasAway = true;
      if (updating.get()) updating.set("installing");
      lostAt = performance.now();
    } else if (session.has("update")) void ask();
    else {
      end();
      update.set(null);
    }
  });
  // Nothing was tried while nobody looked.
  document.addEventListener("visibilitychange", () => (lostAt = performance.now()));
}

/** One word about the computer. That it is away during an update is as it should be. */
export function statusOf(text: Text): string {
  if (updating.get()) return text.updating;
  return link.get().is === "ready" ? text.connected : text.notConnected;
}

export function useStatus(): string {
  useValue(link);
  useValue(updating);
  return statusOf(useText());
}
