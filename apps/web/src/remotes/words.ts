import type { RemoteSummary, View } from "../protocol/messages.ts";

/** A text of a remote for somebody who reads this language. Older agents send no translations. Remotes that people wrote stay as they are. */
export function inLanguage(of: RemoteSummary | View, language: string, text: string): string {
  const words = of.translations?.[language];
  return words && Object.hasOwn(words, text) ? words[text]! : text;
}

/** The whole remote. What its controls send to the computer does not change. */
export function translated(remote: View, language: string): View {
  if (!remote.translations?.[language]) return remote;
  const say = (text: string) => inLanguage(remote, language, text);
  return {
    ...remote,
    name: say(remote.name),
    rows: remote.rows.map((row) => ({
      ...row,
      controls: row.controls.map((control) => ({
        ...control,
        ...("label" in control && control.label && { label: say(control.label) }),
        ...("text" in control && { text: say(control.text) }),
        ...("items" in control && control.items && { items: control.items.map((item) => ({ ...item, label: say(item.label) })) }),
      })),
    })),
  };
}
