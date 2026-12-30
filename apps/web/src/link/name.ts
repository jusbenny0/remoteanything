/** What a browser says about itself. */
export interface Browser {
  userAgent: string;
  /** Only in Chromium, and only on a page that came over an encrypted connection. */
  userAgentData?: { getHighEntropyValues(hints: string[]): Promise<{ model?: string }> };
}

const NAMES: Record<string, string> = {
  "Mac OS X": "Mac",
  FxiOS: "Firefox",
  SamsungBrowser: "Samsung Internet",
  Edg: "Edge",
  OPR: "Opera",
  CriOS: "Chrome",
};

/** What the computer calls this device when it asks whether to let it in. */
export async function deviceName({ userAgent, userAgentData }: Browser): Promise<string> {
  // Android says that it is Linux first.
  const system = (/Android/.exec(userAgent) ?? /iPhone|iPad|Windows|Mac OS X|Linux/.exec(userAgent))?.[0] ?? "Browser";
  const browser = /Firefox|FxiOS|SamsungBrowser|Edg|OPR|CriOS|Chrome|Safari/.exec(userAgent)?.[0];
  const model = system === "Android" ? await modelOf(userAgentData) : "";
  return [model || system, browser].map((name) => (name && NAMES[name]) || name).filter(Boolean).join(", ");
}

/** The computer takes at most 64 characters for the whole name. Connecting does not wait for a browser that never answers. */
async function modelOf(data: Browser["userAgentData"]): Promise<string> {
  let timer = 0;
  const late = new Promise<undefined>((resolve) => (timer = setTimeout(resolve, 300)));
  try {
    const values = await Promise.race([data?.getHighEntropyValues(["model"]), late]);
    return values?.model?.trim().slice(0, 40) ?? "";
  } catch {
    return "";
  } finally {
    clearTimeout(timer);
  }
}
