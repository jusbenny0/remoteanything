import { Level } from "../media/volume.tsx";
import type { ReplyOf } from "../protocol/messages.ts";
import { feed, useTopic } from "../state/feed.ts";
import { computer } from "../state/link.ts";
import { useText } from "../state/text.ts";
import { Row } from "../ui/list.tsx";
import { act } from "./answer.ts";

type Audio = ReplyOf<"audio">;

/** Where the sound goes and how loud each program is. */
export function Sound() {
  const text = useText();
  const audio = useTopic("audio");
  if (!audio) return null;
  const change = (part: "outputs" | "programs", id: string, changes: Partial<Audio["programs"][number]>) =>
    feed.expect("audio", {
      ...audio,
      [part]: audio[part].map((sound) => (sound.id === id ? { ...sound, ...changes } : sound)),
    });
  const level = (part: "outputs" | "programs", { id, name, level, muted }: Audio["programs"][number]) => (
    <Level
      name={name}
      level={level}
      muted={muted}
      mute={(muted) => {
        change(part, id, { muted });
        void act({ type: "audio.set", sound: id, mute: muted ? "on" : "off" });
      }}
      slide={(level) => computer()?.do({ type: "audio.set", sound: id, level, mute: "off" }).catch(() => {})}
      choose={(level) => change(part, id, { level, muted: false })}
    />
  );
  const output = audio.outputs.find((sound) => sound.active);
  const choose = (id: string) => {
    feed.expect("audio", { ...audio, outputs: audio.outputs.map((sound) => ({ ...sound, active: sound.id === id })) });
    void act({ type: "audio.output", sound: id });
  };
  return (
    <div class="list-page">
      <h2 class="list-head">{text.output}</h2>
      <ul class="list">
        {audio.outputs.map(({ id, name, active }) => (
          <Row key={id} name={name} current={active} onPress={() => choose(id)} />
        ))}
      </ul>
      {output && level("outputs", output)}
      {audio.programs.length > 0 && (
        <>
          <h2 class="list-head">{text.programs}</h2>
          {audio.programs.map((sound) => (
            <div class="sound" key={sound.id}>
              <span>{sound.name}</span>
              {level("programs", sound)}
            </div>
          ))}
        </>
      )}
    </div>
  );
}
