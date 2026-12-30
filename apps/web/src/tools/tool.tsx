import type { ComponentType } from "preact";
import { link } from "../state/link.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Apps } from "./apps.tsx";
import { ClipboardTool } from "./clipboard.tsx";
import { Files } from "./files.tsx";
import { Lights } from "./lights.tsx";
import { Power } from "./power.tsx";
import { Screen } from "./screen.tsx";
import { Sound } from "./sound.tsx";
import { Tasks } from "./tasks.tsx";
import type { Tool } from "./tools.ts";
import { isAllowed, offered, permissionFor } from "./tools.ts";
import { Windows } from "./windows.tsx";

const VIEWS: Record<Tool, ComponentType<{ path: string }>> = {
  apps: Apps,
  windows: Windows,
  screen: Screen,
  tasks: Tasks,
  files: Files,
  clipboard: ClipboardTool,
  sound: Sound,
  lights: Lights,
  power: Power,
};

export function ToolView({ tool, path }: { tool: Tool; path: string }) {
  const text = useText();
  const { is } = useValue(link);
  if (is === "ready" && !isAllowed(tool)) {
    return (
      <div class="nothing">
        <p>{text.allowFirst}</p>
        <p>
          <code>ractl devices</code>
        </p>
        <p>
          <code>ractl allow ID {permissionFor(tool)}</code>
        </p>
      </div>
    );
  }
  if (is === "ready" && !offered().includes(tool)) return <p class="nothing">{text.errors.unavailable}</p>;
  const View = VIEWS[tool];
  return <View path={path} />;
}
