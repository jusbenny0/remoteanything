import { render } from "preact";
import { parseInvitation } from "./link/login.ts";
import { isUndecided } from "./link/store.ts";
import { Loudness, startVolumeKeys } from "./media/keys.tsx";
import { refresh } from "./remotes/catalogue.ts";
import { colourOf } from "./remotes/paint.ts";
import { Actions } from "./screens/actions.tsx";
import { Computers } from "./screens/computers.tsx";
import { Editor } from "./screens/editor.tsx";
import { Keep } from "./screens/keep.tsx";
import { Keyboard } from "./screens/keyboard.tsx";
import { Media } from "./screens/media.tsx";
import { Mouse } from "./screens/mouse.tsx";
import { Pair } from "./screens/pair.tsx";
import { Ready } from "./screens/ready.tsx";
import { Remote } from "./screens/remote.tsx";
import { Remotes } from "./screens/remotes.tsx";
import { parseRun, Run } from "./screens/run.tsx";
import { Settings } from "./screens/settings.tsx";
import { Sheets } from "./screens/sheets.tsx";
import { followAddresses } from "./state/app.ts";
import { blend, COLOURS } from "./state/colours.ts";
import { startDevice } from "./state/device.ts";
import { feed } from "./state/feed.ts";
import { link, session, startSession } from "./state/link.ts";
import { partsOf, place, startRouting } from "./state/route.ts";
import { settings } from "./state/settings.ts";
import { language } from "./state/text.ts";
import { startUpdates } from "./state/update.ts";
import { useValue } from "./state/value.ts";
import { ToolView } from "./tools/tool.tsx";
import { isTool } from "./tools/tools.ts";
import { Bar } from "./ui/bar.tsx";
import { Menu } from "./ui/menu.tsx";
import { followKeyboard } from "./ui/viewport.ts";

const SCREENS = { mouse: Mouse, keyboard: Keyboard, media: Media, remotes: Remotes, computers: Computers, settings: Settings };

function Screen() {
  const here = useValue(place);
  if (here.startsWith("remote/")) {
    const id = here.slice("remote/".length);
    return <Remote key={id} id={id} />;
  }
  if (here === "remotes/ready") return <Ready />;
  const own = partsOf(here);
  if (own) return isTool(own.tool) ? <ToolView key={here} tool={own.tool} path={own.path} /> : <Remotes />;
  if (here === "actions" || here.startsWith("actions/")) return <Actions key={here} path={here.slice("actions/".length)} />;
  if (here === "edit" || here.startsWith("edit/")) return <Editor key={here} path={here.slice("edit/".length)} />;
  const Chosen = SCREENS[here as keyof typeof SCREENS];
  return <Chosen />;
}

/** These need the whole height of a phone on its side; what they are is plain to see. */
const TALL = /^(mouse|keyboard|media|own\/screen)$/;

function App() {
  const { is } = useValue(link);
  const here = useValue(place);
  if (is !== "ready" && is !== "connecting") return <Pair />;
  if (session.computer && isUndecided(session.computer)) return <Keep />;
  return (
    <>
      <Menu />
      <div class={TALL.test(here) ? "stage tall" : "stage"}>
        <Bar />
        <main class="screen">
          <Screen />
        </main>
      </div>
      <Sheets />
      <Loudness />
    </>
  );
}

const dark = matchMedia("(prefers-color-scheme: dark)");

function dress(): void {
  const { theme } = settings.get();
  const root = document.documentElement;
  root.lang = language();
  // The surface of the mouse is one with the page around it.
  root.toggleAttribute("data-plain", place.get() === "mouse");
  // A light shows its own colour, and nothing around it has another.
  const isLight = partsOf(place.get())?.tool === "lights";
  root.toggleAttribute("data-light", isLight);
  root.dataset.theme = theme === "auto" ? (dark.matches ? "dark" : "light") : theme;
  const own = colourOf(place.get());
  const kind = root.dataset.theme === "dark" ? "pale" : "deep";
  const app = COLOURS[settings.get().colour] ?? COLOURS.blue;
  const accent = (own ? COLOURS[own] : app)[kind];
  const under = getComputedStyle(root);
  const ground = under.getPropertyValue("--ground");
  const head = own && !isLight ? blend(accent, ground, 0.14) : ground;
  root.toggleAttribute("data-own", own !== null);
  const paint = {
    app: app[kind],
    strip: kind === "deep" ? app.deep : blend(app.deep, "#000000", 0.75),
    accent,
    head,
    "accent-soft": blend(accent, under.getPropertyValue("--key"), 0.12),
  };
  for (const [name, value] of Object.entries(paint)) root.style.setProperty(`--${name}`, value);
  document.querySelector<HTMLMetaElement>('meta[name="theme-color"]')!.content = head;
}

dress();
settings.subscribe(dress);
place.subscribe(dress);
dark.addEventListener("change", dress);
const secret = parseRun(location.hash);
if (secret) render(<Run secret={secret} />, document.body);
else await begin();

async function begin(): Promise<void> {
  // The secret in the address leaves the history before anything else happens.
  const invitation = parseInvitation(location.hash);
  startRouting();
  followKeyboard();
  await startSession();
  feed.start();
  startDevice();
  startVolumeKeys();
  followAddresses();
  startUpdates();
  session.subscribe(() => void (session.state.is === "ready" && refresh()));
  render(<App />, document.body);
  if (invitation) void session.pair(invitation);
  else session.start();
}
