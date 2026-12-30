import type { Connection } from "../link/connection.ts";
import { ticket } from "../link/ticket.ts";
import type { ErrorCode } from "../protocol/messages.ts";
import { Refused } from "../protocol/messages.ts";
import { computer } from "../state/link.ts";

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

export interface Transfer {
  done: Promise<void>;
  readonly stopped: boolean;
  stop(): void;
}

/** Sends a file. `fetch` cannot tell how far it is, the older way can. */
export function upload(connection: Connection, folder: string, file: File, onShare: (share: number) => void): Transfer {
  const request = new XMLHttpRequest();
  let stopped = false;
  const send = async () => {
    const transfer = await connection.ask({ type: "files.upload", folder, name: file.name, size: file.size }, "transfer");
    const url = ticket(transfer.url);
    if (!url) throw new Refused("failed", "");
    if (stopped) throw new Error("stopped");
    await new Promise<void>((resolve, reject) => {
      request.upload.onprogress = (event) => onShare(event.total ? event.loaded / event.total : 0);
      request.onload = () => (request.status < 300 ? resolve() : reject(reasonOf(request)));
      request.onerror = () => reject(new Refused("failed", ""));
      request.onabort = () => reject(new Error("stopped"));
      request.open("PUT", url);
      request.send(file);
    });
  };
  return {
    done: send(),
    get stopped() {
      return stopped;
    },
    stop() {
      stopped = true;
      request.abort();
    },
  };
}

function reasonOf(request: XMLHttpRequest): Refused {
  try {
    const { code, message } = JSON.parse(request.responseText) as { code: ErrorCode; message: string };
    return new Refused(code, message);
  } catch {
    return new Refused("failed", String(request.status));
  }
}
