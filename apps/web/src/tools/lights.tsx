import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { Color, Light } from "../protocol/messages.ts";
import { blend } from "../state/colours.ts";
import { link } from "../state/link.ts";
import { sayWhy } from "../state/notice.ts";
import { close, open, visit } from "../state/route.ts";
import type { Text } from "../state/text.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Dialog } from "../ui/dialog.tsx";
import { tick } from "../ui/feel.ts";
import { Icon } from "../ui/icon.tsx";
import { Pick } from "../ui/pick.tsx";
import { change, hold, lights, refresh, restore, shine, together } from "./lamps.ts";
import { colourAt, hexOf, inkOn, isNear, nameOfHue, PALE, placeOf, READY_HUES, READY_WHITES, RIM, shadeOf, whiteOf } from "./shades.ts";
import { percent } from "./units.ts";

/** Others may use the lights too. */
const ASK_EVERY = 5_000;
/** The least that is not off. */
const LEAST = 0.01;
/** A finger that moved less than this, in pixels, has only touched. */
const STILL = 8;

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

const stateOf = ({ available, on, level }: Light, text: Text): string =>
  !available ? text.lightAway : !on ? text.lightOff : level == null ? text.lightOn : percent(level);
const shareOf = ({ level }: Light): string => `${(level ?? 1) * 100}%`;

/** One light is there at once. Several of them are changed together, and each on a page of its own. */
export function Lights({ path }: { path: string }) {
  const text = useText();
  const known = useLights();
  if (!known) return null;
  const one = known.length === 1 ? known[0] : known.find(({ id }) => id === path);
  if (one) return <Lamp key={one.id} light={one} parts={[one]} />;
  if (!known.length || path) return <p class="nothing">{path ? text.errors.not_found : text.noLights}</p>;
  return (
    <Lamp light={together(known, text.allLights)} parts={known}>
      <div class="lamp-tiles">
        {known.map((light) => {
          const shade = shadeOf(light);
          return (
            <button
              key={light.id}
              type="button"
              class={light.available && light.on ? "lit" : ""}
              style={{ "--share": shareOf(light), "--shade": blend(shade, "#ffffff", 0.6), "--rest": blend(shade, "#ffffff", 0.25) }}
              onClick={() => visit(`own/lights/${encodeURIComponent(light.id)}`)}
            >
              <Icon name="light" />
              <span class="list-text">
                <span>{light.name}</span>
                <small>{stateOf(light, text)}</small>
              </span>
            </button>
          );
        })}
      </div>
    </Lamp>
  );
}

interface Props {
  light: Light;
  /** The lights that it stands for. */
  parts: readonly Light[];
}

function Lamp({ light, parts, children }: Props & { children?: ComponentChildren }) {
  const text = useText();
  const { available, has_temperature, has_color } = light;
  const ids = parts.map(({ id }) => id);
  const then = useRef(parts);
  const hasShade = available && (has_temperature || has_color);
  return (
    <div class="lamp" onPointerDown={hold}>
      <div class="lamp-main">
        <Level light={light} parts={parts} />
        {hasShade && (
          <button
            type="button"
            class="lamp-more"
            aria-label={text.lightColour}
            aria-haspopup="dialog"
            onClick={() => {
              then.current = parts;
              open("shine");
            }}
          >
            <Icon name="palette" />
          </button>
        )}
      </div>
      {!available && <p class="lamp-why">{text.lightAwayWhy}</p>}
      {hasShade && <Ready light={light} ids={ids} />}
      {children}
      <Dialog name="shine" label={text.lightColour} class="sheet lamp-sheet">
        <Shades light={light} ids={ids} onCancel={() => void restore(then.current)} />
      </Dialog>
    </div>
  );
}

/** A touch turns it on and off, a finger that moves takes the brightness along. */
function Level({ light, parts }: Props) {
  const text = useText();
  const { name, available, on, level, has_level } = light;
  const from = useRef<{ y: number; level: number; moved: boolean } | null>(null);
  const ids = parts.map(({ id }) => id);
  const isLit = available && on;
  const shown = level ?? 0;
  const set = (wanted: number) => {
    const next = Math.round(Math.min(1, Math.max(LEAST, wanted)) * 100) / 100;
    if (next !== level || !on) shine(ids, { level: next });
  };
  const shade = shadeOf(light);
  const said = (
    <>
      <Icon name="light" />
      <span>{stateOf(light, text)}</span>
    </>
  );
  return (
    <div class="lamp-level" style={{ "--share": shareOf(light), "--shade": shade, "--on-shade": inkOn(shade) }}>
      <button
        type="button"
        role="switch"
        aria-label={name}
        aria-checked={isLit}
        disabled={!available}
        onPointerDown={(event) => {
          if (!has_level || !event.isPrimary || event.button) return;
          event.currentTarget.setPointerCapture(event.pointerId);
          from.current = { y: event.clientY, level: shown, moved: false };
        }}
        onPointerMove={(event) => {
          const start = from.current;
          if (!start || !event.buttons) return;
          const way = start.y - event.clientY;
          if (!start.moved && Math.abs(way) < STILL) return;
          start.moved = true;
          set(start.level + way / event.currentTarget.clientHeight);
        }}
        onPointerCancel={() => {
          from.current = null;
        }}
        onClick={() => {
          const wasMoved = from.current?.moved;
          from.current = null;
          if (wasMoved) return;
          tick();
          for (const part of parts) if (part.available && part.on === on) void change(part.id, { on: !on });
        }}
      >
        <span class="lamp-said">{said}</span>
        {isLit && (
          <span class="lamp-said fill" aria-hidden="true">
            {said}
          </span>
        )}
      </button>
      {has_level && (
        <input
          type="range"
          class="lamp-touch"
          aria-label={`${name}, ${text.brightness}`}
          aria-valuetext={percent(shown)}
          aria-orientation="vertical"
          min={LEAST}
          max={1}
          step={0.01}
          value={shown}
          disabled={!available}
          onInput={(event) => set(Number(event.currentTarget.value))}
        />
      )}
    </div>
  );
}

/** Whites from warm to cold. Who has no white gets colours. */
function Ready({ light: { on, temperature, color, has_temperature }, ids }: { light: Light; ids: readonly string[] }) {
  const text = useText();
  const all = has_temperature
    ? READY_WHITES.map((ready) => ({ name: wordFor(ready, text), now: { temperature: ready }, is: !color && isNear(temperature, ready) }))
    : READY_HUES.map((hue) => ({
        name: nameOfHue(hue, text.hues),
        now: { color: { hue, saturation: 1 } },
        is: !!color && isNear(color.saturation, 1) && isNear(color.hue, hue, 2),
      }));
  return (
    <div class="lamp-ready">
      {all.map(({ name, now, is }) => (
        <button
          key={name}
          type="button"
          aria-label={name}
          aria-pressed={on && is}
          style={{ "--colour": shadeOf(now) }}
          onClick={() => {
            tick();
            shine(ids, now);
          }}
        />
      ))}
    </div>
  );
}

/** The light follows the finger, so there is only to keep it or to take it back. */
function Shades({ light, ids, onCancel }: { light: Light; ids: readonly string[]; onCancel(): void }) {
  const text = useText();
  const { color, has_temperature, has_color } = light;
  const [kind, setKind] = useState<"white" | "colour">(has_color && (color || !has_temperature) ? "colour" : "white");
  return (
    <div class="lamp-body">
      <header>
        <button type="button" class="round" aria-label={text.close} onClick={close}>
          <Icon name="caretDown" />
        </button>
        <h2>{text.lightColour}</h2>
      </header>
      {has_temperature && has_color && (
        <Pick
          label={text.lightColour}
          value={kind}
          options={[
            { value: "white", label: text.whiteness },
            { value: "colour", label: text.colour },
          ]}
          onChange={(kind) => setKind(kind)}
        />
      )}
      {kind === "white" ? <Whites light={light} ids={ids} /> : <Wheel light={light} ids={ids} />}
      <footer>
        <button
          type="button"
          onClick={() => {
            onCancel();
            close();
          }}
        >
          {text.cancel}
        </button>
        <button type="button" onClick={close}>
          {text.done}
        </button>
      </footer>
    </div>
  );
}

type Touch = PointerEvent & { currentTarget: HTMLElement };

/** Tells where the finger is, from 0 to 1 in both directions, from its first touch on. */
function follow(tell: (right: number, down: number) => void) {
  const at = (event: Touch) => {
    const { left, top, width, height } = event.currentTarget.getBoundingClientRect();
    tell((event.clientX - left) / width, (event.clientY - top) / height);
  };
  return {
    onPointerDown(event: Touch) {
      if (!event.isPrimary || event.button) return;
      event.currentTarget.setPointerCapture(event.pointerId);
      at(event);
    },
    onPointerMove(event: Touch) {
      if (event.isPrimary && event.buttons) at(event);
    },
  };
}

function Whites({ light: { name, temperature }, ids }: { light: Light; ids: readonly string[] }) {
  const text = useText();
  const set = (temperature: number) => shine(ids, { temperature: Math.round(Math.min(1, Math.max(0, temperature)) * 100) / 100 });
  return (
    <div class="lamp-whites" style={{ "--shades": READY_WHITES.map(whiteOf).join(", ") }} {...follow((_, down) => set(down))}>
      {temperature != null && (
        <span class="lamp-thumb" style={{ top: `calc(23px + (100% - 46px) * ${temperature})`, "--thumb": whiteOf(temperature) }} />
      )}
      <input
        type="range"
        class="lamp-touch"
        aria-label={`${name}, ${text.whiteness}`}
        aria-valuetext={wordFor(temperature ?? 0.5, text)}
        min={0}
        max={1}
        step={0.01}
        value={temperature ?? 0.5}
        onInput={(event) => set(Number(event.currentTarget.value))}
      />
    </div>
  );
}

function Wheel({ light: { name, color }, ids }: { light: Light; ids: readonly string[] }) {
  const text = useText();
  const set = (color: Color) => shine(ids, { color });
  const { hue, saturation } = color ?? { hue: 0, saturation: 0 };
  const { right, down } = placeOf({ hue, saturation });
  return (
    <div class="lamp-wheel" style={{ "--shades": RIM, "--pale": PALE }} {...follow((right, down) => set(colourAt(right * 2 - 1, down * 2 - 1)))}>
      {color && (
        <span class="lamp-thumb" style={{ left: `${50 + right * 50}%`, top: `${50 + down * 50}%`, "--thumb": hexOf(color) }} />
      )}
      <input
        type="range"
        class="lamp-touch"
        aria-label={`${name}, ${text.hue}`}
        aria-valuetext={nameOfHue(hue, text.hues)}
        min={0}
        max={359}
        value={hue}
        onInput={(event) => set({ hue: Number(event.currentTarget.value), saturation: saturation || 1 })}
      />
      <input
        type="range"
        class="lamp-touch"
        aria-label={`${name}, ${text.saturation}`}
        aria-valuetext={percent(saturation)}
        min={0}
        max={1}
        step={0.01}
        value={saturation}
        onInput={(event) => set({ hue, saturation: Number(event.currentTarget.value) })}
      />
    </div>
  );
}

const wordFor = (temperature: number, text: Text) =>
  `${temperature < 0.34 ? text.warm : temperature < 0.67 ? text.neutral : text.cold}, ${percent(temperature)}`;
