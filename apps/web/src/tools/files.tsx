import { useRef, useState } from "preact/hooks";
import type { ReplyOf } from "../protocol/messages.ts";
import { computer } from "../state/link.ts";
import { say, sayWhy } from "../state/notice.ts";
import { visit } from "../state/route.ts";
import { language, useText } from "../state/text.ts";
import { Icon } from "../ui/icon.tsx";
import { Row } from "../ui/list.tsx";
import { act } from "../state/act.ts";
import { useAnswer } from "./answer.ts";
import type { Transfer } from "./transfer.ts";
import { download, upload } from "./transfer.ts";
import { sizeOf } from "./units.ts";

type Folder = ReplyOf<"folder">;
type Entry = Folder["entries"][number];

/** A folder that the computer shares. Back leads out of it like out of any page. */
export function Files({ path }: { path: string }) {
  const text = useText();
  const [hidden, setHidden] = useState(false);
  const [open, setOpen] = useState<string | null>(null);
  const [folder, refresh] = useAnswer({ type: "files.list", path, hidden }, "folder");
  /** Entries after the first answer, which is all that most folders need. */
  const [rest, setRest] = useState<{ after: Folder; entries: Entry[]; next: string | null } | null>(null);
  if (!folder) return null;
  const added = rest?.after === folder ? rest : null;
  const entries = [...folder.entries, ...(added?.entries ?? [])];
  const next = added ? added.next : folder.next;
  const more = async (after: string) => {
    try {
      const page = await computer()?.ask({ type: "files.list", path, hidden, after }, "folder");
      if (page) setRest({ after: folder, entries: [...(added?.entries ?? []), ...page.entries], next: page.next ?? null });
    } catch (error) {
      sayWhy(error);
    }
  };
  const inside = (name: string) => (path ? `${path}/${name}` : name);
  const enter = (to: string) =>
    visit(to ? `own/files/${to.split("/").map(encodeURIComponent).join("/")}` : "own/files");
  const above = path.split("/").slice(0, -1);
  const press = ({ name, kind }: Entry) => {
    if (kind === "folder") enter(inside(name));
    else setOpen(open === name ? null : name);
  };
  return (
    <div class="tool">
      <div class="list-page">
        <ul class="list">
          {path && (
            <Row
              name={above.at(-1) ?? text.tools.files}
              picture={<span class="list-picture"><Icon name="up" /></span>}
              onPress={() => enter(above.join("/"))}
            />
          )}
          {entries.map((entry) => {
            const isOpen = open === entry.name;
            const isFile = entry.kind === "file";
            return (
              <Row
                key={entry.name}
                name={entry.name}
                note={isFile && `${sizeOf(entry.size)}, ${dayOf(entry.modified)}`}
                picture={<span class="list-picture"><Icon name={isFile ? "file" : "folder"} /></span>}
                open={isFile ? isOpen : undefined}
                onPress={() => press(entry)}
              >
                {isOpen && (
                  <span class="list-actions">
                    <button
                      type="button"
                      class="button"
                      onClick={async () => {
                        const name = entry.name;
                        if (await act({ type: "files.open", path: inside(name) })) say((text) => text.opens(name));
                      }}
                    >
                      {text.openThere}
                    </button>
                    <button type="button" class="button" onClick={() => void download(inside(entry.name)).catch(sayWhy)}>
                      {text.download}
                    </button>
                  </span>
                )}
              </Row>
            );
          })}
        </ul>
        {entries.length === 0 && <p class="nothing">{path ? text.folderEmpty : text.noFolders}</p>}
        {next && (
          <button type="button" class="link" onClick={() => void more(next)}>
            {text.more}
          </button>
        )}
        {path && (
          <button type="button" class="link" onClick={() => setHidden(!hidden)}>
            {hidden ? text.hideHidden : text.showHidden}
          </button>
        )}
      </div>
      {path && <Upload folder={path} done={() => void refresh()} />}
    </div>
  );
}

function Upload({ folder, done }: { folder: string; done(): void }) {
  const text = useText();
  const input = useRef<HTMLInputElement>(null);
  const [running, setRunning] = useState<{ name: string; share: number } | null>(null);
  const transfer = useRef<Transfer | null>(null);
  const send = async (files: File[]) => {
    for (const file of files) {
      const connection = computer();
      if (!connection) break;
      transfer.current = upload(connection, folder, file, (share) => setRunning({ name: file.name, share }));
      setRunning({ name: file.name, share: 0 });
      try {
        await transfer.current.done;
      } catch (error) {
        if (!transfer.current.stopped) sayWhy(error);
        break;
      }
    }
    setRunning(null);
    done();
  };
  return (
    <div class="tool-foot">
      {running ? (
        <div class="row">
          <label class="upload">
            <span>{running.name}</span>
            <progress value={running.share} />
          </label>
          <button type="button" class="button" onClick={() => transfer.current?.stop()}>
            {text.cancel}
          </button>
        </div>
      ) : (
        <button type="button" class="control" onClick={() => input.current?.click()}>
          {text.upload}
        </button>
      )}
      <input
        ref={input}
        type="file"
        multiple
        hidden
        onChange={(event) => {
          const files = [...(event.currentTarget.files ?? [])];
          event.currentTarget.value = "";
          void send(files);
        }}
      />
    </div>
  );
}

const dayOf = (seconds: number): string =>
  new Date(seconds * 1000).toLocaleDateString(language(), { day: "numeric", month: "numeric", year: "numeric" });
