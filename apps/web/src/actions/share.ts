/** Copies a text, also where the browser does not trust the page enough for the usual way. */
export async function copy(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const area = document.createElement("textarea");
    area.value = text;
    area.readOnly = true;
    area.style.cssText = "position: fixed; opacity: 0";
    document.body.append(area);
    area.select();
    const done = document.execCommand("copy");
    area.remove();
    return done;
  }
}

interface TagWriter {
  write(message: { records: { recordType: "url"; data: string }[] }): Promise<void>;
}
const { NDEFReader } = globalThis as { NDEFReader?: new () => TagWriter };

/** Only Chrome on Android offers it, and only to pages it trusts. */
export const canWriteTag = NDEFReader !== undefined;

/** Waits for a tag at the back of the phone and writes the address on it. */
export const writeTag = (url: string): Promise<void> => new NDEFReader!().write({ records: [{ recordType: "url", data: url }] });
