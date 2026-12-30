import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { Touchpad } from "../pointer/touchpad.tsx";
import { attach } from "../pointer/surface.ts";
import { Direct } from "../screen/direct.ts";
import { isClose, Lens } from "../screen/lens.ts";
import { Stream } from "../screen/stream.ts";
import { Phone } from "../screens/keyboard.tsx";
import { computer, link, session } from "../state/link.ts";
import { sayWhy } from "../state/notice.ts";
import { read, write } from "../state/storage.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { tick } from "../ui/feel.ts";
import { Icon } from "../ui/icon.tsx";
import { useAnswer } from "./answer.ts";

/** Before that the computer is only starting. */
const ASKING = 1_500;
/** Enough to read when the picture is brought closer. */
const WIDTH = { least: 1_280, most: 1_920 };

/** The screen of the computer, to touch. With the keyboard open it stays in sight. */
export function Screen() {
  const text = useText();
  const [monitors] = useAnswer({ type: "screen.monitors" }, "monitors");
  const [chosen, setChosen] = useState(read<string>("monitor"));
  const [writing, setWriting] = useState(false);
  const monitor = monitors?.find(({ id }) => id === chosen) ?? monitors?.[0];
  const { stream, again } = useStream(monitor?.id);
  if (!monitors) return null;
  if (!monitor) return <p class="nothing">{text.errors.unavailable}</p>;
  const choose = (id: string) => {
    write("monitor", id);
    setChosen(id);
  };
  const picture = <Picture key={monitor.id} stream={stream} monitor={monitor.id} again={again} />;
  if (writing) {
    return (
      <Phone
        last={
          <button type="button" class="key" aria-label={text.close} onClick={() => setWriting(false)}>
            <Icon name="caretDown" />
          </button>
        }
      >
        {picture}
      </Phone>
    );
  }
  return (
    <div class="tool wide">
      {picture}
      <div class="tool-foot">
        <div class="tool-keys joined">
          {monitors.length > 1 &&
            monitors.map(({ id, name }) => (
              <button
                key={id}
                type="button"
                class="control"
                aria-pressed={id === monitor.id}
                onPointerDown={() => tick()}
                onClick={() => choose(id)}
              >
                {name}
              </button>
            ))}
          <button type="button" class="control" aria-label={text.keyboard} onClick={() => setWriting(true)}>
            <Icon name="keyboard" />
          </button>
        </div>
      </div>
    </div>
  );
}

/** Pictures while there is a connection. They start again after every interruption. */
function useStream(monitor: string | undefined) {
  const { is } = useValue(link);
  const [stream, setStream] = useState<Stream | null>(null);
  const [count, setCount] = useState(0);
  useEffect(() => {
    const connection = computer();
    if (!connection || !monitor) return;
    const pixels = Math.max(innerWidth, innerHeight) * devicePixelRatio;
    const started = new Stream(connection, monitor, Math.min(WIDTH.most, Math.max(WIDTH.least, pixels)));
    setStream(started);
    return () => {
      started.stop();
      setStream(null);
    };
  }, [is, monitor, count]);
  return { stream, again: () => setCount((before) => before + 1) };
}

function Picture({ stream, monitor, again }: { stream: Stream | null; monitor: string; again(): void }) {
  const text = useText();
  const view = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const lens = useMemo(() => new Lens(), []);
  const [state, setState] = useState(stream?.state ?? "starting");
  const [isAsking, setAsking] = useState(false);
  const canPoint = session.has("point") && session.allows("input");

  const place = () => {
    // The observer may still report once after both are gone.
    if (!view.current || !canvas.current) return;
    const { clientWidth, clientHeight } = view.current;
    const { width, height } = canvas.current;
    isClose.set(lens.zoom > 1);
    lens.fit({ width: clientWidth, height: clientHeight }, { width, height });
    const box = lens.box;
    canvas.current.style.transform = `translate(${box.left}px, ${box.top}px) scale(${box.width / width})`;
  };

  useEffect(() => {
    const watching = new ResizeObserver(place);
    watching.observe(view.current!);
    return () => {
      watching.disconnect();
      isClose.set(false);
    };
  }, []);

  useEffect(() => {
    if (!stream) return setState("starting");
    const show = () => {
      const { picture } = stream;
      const paper = canvas.current;
      // One may still arrive while this makes room for the keyboard.
      if (!paper) return;
      setState(stream.state);
      if (stream.state === "stopped" && stream.error) sayWhy(stream.error);
      if (!picture) return;
      if (paper.width !== picture.width || paper.height !== picture.height) {
        paper.width = picture.width;
        paper.height = picture.height;
        place();
      }
      paper.getContext("2d")!.drawImage(picture, 0, 0);
    };
    show();
    return stream.subscribe(show);
  }, [stream]);

  useEffect(() => {
    if (canPoint) return attach(view.current!, new Direct(lens, monitor, place));
  }, [canPoint, monitor]);

  useEffect(() => {
    setAsking(false);
    if (state !== "starting" || !stream) return;
    const timer = setTimeout(() => setAsking(true), ASKING);
    return () => clearTimeout(timer);
  }, [state, stream]);

  return (
    <div class="touchpad screen-view" ref={view} role="application" aria-label={text.tools.screen}>
      <canvas ref={canvas} hidden={state !== "running"} />
      {!canPoint && session.allows("input") && <Touchpad />}
      {state === "starting" && isAsking && <p class="nothing">{text.screenWaits}</p>}
      {state === "stopped" && (
        <div class="nothing" onPointerDown={(event) => event.stopPropagation()}>
          <p>{text.screenStopped}</p>
          <button type="button" class="button" onClick={again}>
            {text.startAgain}
          </button>
        </div>
      )}
    </div>
  );
}
