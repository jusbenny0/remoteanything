import { useState } from "preact/hooks";
import type { Request } from "../protocol/messages.ts";
import { useTopic } from "../state/feed.ts";
import { useText } from "../state/text.ts";
import { Sign } from "../ui/sign.tsx";
import { Picture, Row } from "../ui/list.tsx";
import { act } from "../state/act.ts";

type Action = Extract<Request, { type: "windows.control" }>["action"];

export function Windows() {
  const text = useText();
  const known = useTopic("windows");
  /** The one that was touched last. Only that one can be closed. */
  const [touched, setTouched] = useState<string | null>(null);
  if (!known) return null;
  const { windows, desktops } = known;
  const here = desktops.find((desktop) => desktop.active)?.id;
  const active = windows.find((window) => window.active);
  const control = (window: string, action: Action) => void act({ type: "windows.control", window, action });
  /** The desktop of a window that is not on the one in front. */
  const elsewhere = (on: string[] | undefined) =>
    on?.length && here && !on.includes(here) ? desktops.find((desktop) => on.includes(desktop.id))?.name : undefined;
  return (
    <div class="tool">
      <div class="list-page bare calm">
        <ul class="list">
          {windows.map(({ id, title, app_name: app, icon_url: icon, desktops: on, minimized }) => (
            <Row
              key={id}
              name={title || app || text.unnamed}
              note={minimized ? text.minimized : elsewhere(on)}
              picture={<Picture url={icon} instead="app" />}
              current={id === active?.id}
              onPress={() => {
                setTouched(id);
                control(id, "focus");
              }}
            >
              {touched === id && (
                <span class="list-actions">
                  <button
                    type="button"
                    class="button"
                    aria-label={text.closeWindow(title || app || text.unnamed)}
                    onClick={() => control(id, "close")}
                  >
                    {text.close}
                  </button>
                </span>
              )}
            </Row>
          ))}
        </ul>
        {windows.length === 0 && <p class="nothing">{text.noWindows}</p>}
      </div>
      <div class="tool-foot">
        {desktops.length > 1 && (
          <div class="tool-keys joined" role="group" aria-label={text.desktops}>
            {desktops.map(({ id, name, active }) => (
              <button
                key={id}
                type="button"
                class="control"
                aria-pressed={active}
                onClick={() => void act({ type: "desktops.switch", desktop: id })}
              >
                {name}
              </button>
            ))}
          </div>
        )}
        {active && (
          <div class="tool-keys joined" role="group" aria-label={active.title}>
            <button type="button" class="control" onClick={() => control(active.id, "minimize")}>
              <Sign icon="minimize" label={text.minimize} />
            </button>
            <button
              type="button"
              class="control"
              aria-pressed={active.maximized}
              onClick={() => control(active.id, "maximize")}
            >
              <Sign icon="maximize" label={text.maximize} />
            </button>
            <button
              type="button"
              class="control"
              aria-pressed={active.fullscreen}
              onClick={() => control(active.id, "fullscreen")}
            >
              <Sign icon="fullscreen" label={text.fullscreen} />
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
