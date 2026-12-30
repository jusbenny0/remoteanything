import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import type { Light } from "../protocol/messages.ts";
import { link } from "../state/link.ts";
import { sayWhy } from "../state/notice.ts";
import type { Text } from "../state/text.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { tick } from "../ui/feel.ts";
import { Row } from "../ui/list.tsx";
import { Slider } from "../ui/slider.tsx";
import { change, lights, refresh } from "./lamps.ts";
import { percent } from "./units.ts";

/** Others may use the lights too. */
const ASK_EVERY = 5_000;

/** Asks for the lights while they are shown. */
export function useLights(): readonly Light[] | null {
  const { is } = useValue(link);
  useEffect(() => {
    if (is !== "ready") return;
    refresh().catch(sayWhy);
    const again = () => document.visibilityState === "visible" && void refresh().catch(() => {});
    const timer = setInterval(again, ASK_EVERY);
    return () => clearInterval(timer);
  }, [is]);
  return useValue(lights);
}

export function Lights() {
  const text = useText();
  const known = useLights();
  const [isOpen, setOpen] = useState<string | null>(null);
  if (!known) return null;
  if (!known.length) return <p class="nothing">{text.noLights}</p>;
  return (
    <div class="list-page">
      <ul class="list">
        {known.map((light) => {
          const more = light.available && (light.has_level || light.has_temperature || light.has_color);
          const open = more ? isOpen === light.id : undefined;
          return [
            <Row
              key={light.id}
              name={light.name}
              note={!light.available && text.lightAway}
              open={open}
              onPress={more ? () => setOpen(open ? null : light.id) : undefined}
            >
              <input
                type="checkbox"
                role="switch"
                class="light-switch"
                aria-label={light.name}
                checked={light.available && light.on}
                disabled={!light.available}
                onChange={(event) => {
                  tick();
                  void change(light.id, { on: event.currentTarget.checked });
                }}
              />
            </Row>,
            open && <Shine key={`${light.id} more`} light={light} />,
          ];
        })}
      </ul>
    </div>
  );
}

/** How a light shines. Moving any of it turns the light on. */
function Shine({ light }: { light: Light }) {
  const text = useText();
  const { id, level, temperature, color } = light;
  return (
    <li class="light">
      {light.has_level && (
        <Part label={text.brightness}>
          <Slider
            label={`${light.name}, ${text.brightness}`}
            value={level ?? 0}
            min={0.01}
            spoken={percent(level ?? 0)}
            onSlide={(level) => change(id, { level })}
          />
        </Part>
      )}
      {light.has_temperature && (
        <Part label={text.whiteness} track="white">
          <Slider
            label={`${light.name}, ${text.whiteness}`}
            value={temperature ?? 0.5}
            spoken={temperature == null ? text.notUsed : wordFor(temperature, text)}
            onSlide={(temperature) => change(id, { temperature })}
          />
        </Part>
      )}
      {light.has_color && (
        <Part label={text.colour} track="hue">
          <Slider
            label={`${light.name}, ${text.colour}`}
            value={color?.hue ?? 0}
            max={360}
            step={1}
            spoken={color ? nameOfHue(color.hue, text) : text.notUsed}
            onSlide={(hue) => change(id, { color: { hue, saturation: 1 } })}
          />
        </Part>
      )}
    </li>
  );
}

function Part({ label, track, children }: { label: string; track?: "white" | "hue"; children: ComponentChildren }) {
  return (
    <div class={track ? `row light-${track}` : "row"}>
      <span aria-hidden="true">{label}</span>
      {children}
    </div>
  );
}

const wordFor = (temperature: number, text: Text) =>
  `${temperature < 0.34 ? text.warm : temperature < 0.67 ? text.neutral : text.cold}, ${percent(temperature)}`;

/** Where each name begins on the colour wheel. */
const BEGINS = [0, 16, 46, 71, 161, 201, 261, 301, 341];

export function nameOfHue(hue: number, { hues }: Text): string {
  const place = BEGINS.findLastIndex((begin) => hue >= begin);
  return hues[place % hues.length]!;
}
