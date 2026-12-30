import type { Connection } from "../link/connection.ts";
import { Disconnected } from "../link/connection.ts";
import { ticket } from "../link/ticket.ts";
import type { ErrorCode } from "../protocol/messages.ts";
import { Refused } from "../protocol/messages.ts";
import { computer, link } from "../state/link.ts";
import type { Line } from "../state/notice.ts";
import { say, why } from "../state/notice.ts";
import { Value } from "../state/value.ts";

/** Lets the browser fetch a file the way it fetches any other. */
export async function download(path: string): Promise<void> {
  const transfer = await computer()?.ask({ type: "files.download", path }, "transfer");
  const url = ticket(transfer?.url);
  if (!transfer || !url) return;
  const link = document.createElement("a");
  link.href = url;
  link.download = transfer.name;
  link.click();
}

/** The file on its way to the computer. It goes on when its folder is left. */
export const uploading = new Value<{ name: string; share: number } | null>(null);

let stop = new AbortController();
export const stopUpload = (): void => stop.abort();

/** Sends files one after another. One that fails does not hold up the others. */
export async function upload(folder: string, files: File[]): Promise<void> {
  if (uploading.get() || files.length === 0) return;
  stop = new AbortController();
  const { signal } = stop;
  const failed: { name: string; line: Line }[] = [];
  for (const file of files) {
    const { name } = file;
    uploading.set({ name, share: 0 });
    try {
      const url = await place(folder, file, signal);
      await put(url, file, signal, (share) => uploading.set({ name, share }));
    } catch (error) {
      if (signal.aborted) break;
      failed.push({ name, line: why(error) ?? ((text) => text.failed) });
    }
  }
  uploading.set(null);
  if (failed.length > 0) say((text) => failed.map(({ name, line }) => (files.length > 1 ? `${name}: ` : "") + line(text)).join(" "));
}

/** Where the file goes. Choosing it hid the page, so the connection may only be coming back. */
async function place(folder: string, file: File, signal: AbortSignal): Promise<string> {
  for (let before: Connection | null = null; ; ) {
    const connection = await nextConnection(before, signal);
    try {
      const asked = connection.ask({ type: "files.upload", folder, name: file.name, size: file.size }, "transfer");
      const stopped = new Promise<never>((_, reject) => signal.addEventListener("abort", () => reject(signal.reason)));
      const { url } = await Promise.race([asked, stopped]);
      const address = ticket(url);
      if (!address) throw new Refused("failed", "");
      return address;
    } catch (error) {
      // Nothing was sent yet, so it can be asked again.
      if (!(error instanceof Disconnected) || connection.isOpen) throw error;
      before = connection;
    }
  }
}

/** The connection, as soon as there is one other than this. */
function nextConnection(before: Connection | null, signal: AbortSignal): Promise<Connection> {
  return new Promise((resolve, reject) => {
    const settle = () => {
      const connection = computer();
      const isOver = signal.aborted || !["ready", "connecting"].includes(link.get().is);
      if (!isOver && (!connection || connection === before)) return;
      end();
      if (connection && !isOver) resolve(connection);
      else reject(new Disconnected());
    };
    const end = () => {
      unsubscribe();
      signal.removeEventListener("abort", settle);
    };
    const unsubscribe = link.subscribe(settle);
    signal.addEventListener("abort", settle);
    settle();
  });
}

/** `fetch` cannot tell how far it is, the older way can. */
function put(url: string, file: File, signal: AbortSignal, onShare: (share: number) => void): Promise<void> {
  return new Promise((resolve, reject) => {
    const request = new XMLHttpRequest();
    request.upload.onprogress = (event) => onShare(event.total ? event.loaded / event.total : 0);
    request.onload = () => (request.status < 300 ? resolve() : reject(reasonOf(request)));
    request.onerror = () => reject(new Refused("failed", ""));
    request.onabort = () => reject(new Error("stopped"));
    signal.addEventListener("abort", () => request.abort());
    request.open("PUT", url);
    request.send(file);
  });
}

function reasonOf(request: XMLHttpRequest): Refused {
  try {
    const { code, message } = JSON.parse(request.responseText) as { code: ErrorCode; message: string };
    return new Refused(code, message);
  } catch {
    return new Refused("failed", String(request.status));
  }
}
