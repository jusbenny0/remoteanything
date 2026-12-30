import type { View } from "../protocol/messages.ts";

/** Language, then a text as it is written in the remote, then its translation. Older agents do not send it. */
type Words = Record<string, Record<string, string>>;
type Worded<T> = T & { translations?: Words };

/** A text of a remote for somebody who reads this language. Remotes that people wrote stay as they are. */
export function inLanguage(of: object, language: string, text: string): string {
  const words = (of as Worded<object>).translations?.[language];
  return words && Object.hasOwn(words, text) ? words[text]! : text;
}

/** The whole remote. What its controls send to the computer does not change. */
export function translated(remote: View, language: string): View {
  if (!(remote as Worded<View>).translations?.[language]) return remote;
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
