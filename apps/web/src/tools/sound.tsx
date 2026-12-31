import { Level } from "../media/volume.tsx";
import type { ReplyOf } from "../protocol/messages.ts";
import { feed, useTopic } from "../state/feed.ts";
import { useText } from "../state/text.ts";
import { Icon } from "../ui/icon.tsx";
import { Row } from "../ui/list.tsx";
import { act, set } from "../state/act.ts";

type Audio = ReplyOf<"audio">;

/** Where the sound goes and how loud each program is. */
export function Sound() {
  const text = useText();
  const audio = useTopic("audio");
  if (!audio) return null;
  const level = (part: "outputs" | "programs", { id, name, level, muted }: Audio["programs"][number]) => (
    <Level
      name={name}
      level={level}
      muted={muted}
      mute={(muted) => {
        const changed = audio[part].map((sound) => (sound.id === id ? { ...sound, muted } : sound));
        const undo = feed.expect("audio", { ...audio, [part]: changed });
        void act({ type: "audio.set", sound: id, mute: muted ? "on" : "off" }).then((done) => done || undo());
      }}
      slide={(level) => set({ type: "audio.set", sound: id, level, mute: "off" }, "audio", "audio")}
    />
  );
  const output = audio.outputs.find((sound) => sound.active);
  const choose = (id: string) => {
    const outputs = audio.outputs.map((sound) => ({ ...sound, active: sound.id === id }));
    const undo = feed.expect("audio", { ...audio, outputs });
    void act({ type: "audio.output", sound: id }).then((done) => done || undo());
  };
  return (
    <div class="list-page bare calm">
      <h2 class="list-head">{text.output}</h2>
      <ul class="list">
        {audio.outputs.map(({ id, name, active }) => (
          <Row key={id} name={name} current={active} onPress={() => choose(id)}>
            {active && (
              <span class="list-check">
                <Icon name="check" />
              </span>
            )}
          </Row>
        ))}
        {output && <li class="sound">{level("outputs", output)}</li>}
      </ul>
      {audio.programs.length > 0 && (
        <>
          <h2 class="list-head">{text.programs}</h2>
          <ul class="list">
            {audio.programs.map((sound) => (
              <li class="sound" key={sound.id}>
                <span>{sound.name}</span>
                {level("programs", sound)}
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}
