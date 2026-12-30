import { render } from "preact";
import { parseInvitation } from "./link/login.ts";
import { Keyboard } from "./screens/keyboard.tsx";
import { Mouse } from "./screens/mouse.tsx";
import { Pair } from "./screens/pair.tsx";
import { Sheets } from "./screens/sheets.tsx";
import { link, session, startSession } from "./state/link.ts";
import { place, startRouting } from "./state/route.ts";
import { settings } from "./state/settings.ts";
import { language } from "./state/text.ts";
import { useValue } from "./state/value.ts";
import { Bar } from "./ui/bar.tsx";
import { Dock } from "./ui/dock.tsx";
import { Menu } from "./ui/menu.tsx";
import { followKeyboard } from "./ui/viewport.ts";

const SCREENS = { mouse: Mouse, keyboard: Keyboard };

function App() {
  const Screen = SCREENS[useValue(place)];
  const { is } = useValue(link);
  if (is !== "ready" && is !== "connecting") return <Pair />;
  return (
    <>
      <Menu />
      <div class="stage">
        <Bar />
        <main class="screen">
          <Screen />
        </main>
        <Dock />
      </div>
      <Sheets />
    </>
  );
}

const dark = matchMedia("(prefers-color-scheme: dark)");

function dress(): void {
  const { theme } = settings.get();
  const root = document.documentElement;
  root.lang = language();
  root.dataset.theme = theme === "auto" ? (dark.matches ? "dark" : "light") : theme;
  const colour = getComputedStyle(root).getPropertyValue("--ground");
  document.querySelector<HTMLMetaElement>('meta[name="theme-color"]')!.content = colour;
}

// The secret in the address leaves the history before anything else happens.
const invitation = parseInvitation(location.hash);
startRouting();
followKeyboard();
dress();
settings.subscribe(dress);
dark.addEventListener("change", dress);

await startSession();
render(<App />, document.body);
if (invitation) void session.pair(invitation);
else session.start();
