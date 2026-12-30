import type { Permission } from "../protocol/messages.ts";
import { session } from "../state/link.ts";
import type { Text } from "../state/text.ts";

/** What every computer can do without a remote being written for it. */
export const TOOLS = ["apps", "windows", "screen", "tasks", "files", "clipboard", "sound", "lights", "power"] as const;
export type Tool = (typeof TOOLS)[number];

export const isTool = (name: string): name is Tool => (TOOLS as readonly string[]).includes(name);

/** `feature` is `null` where the first agents already could do something. */
const NEEDS: Record<Tool, { permission: Permission; feature: string | null }> = {
  apps: { permission: "launch", feature: "apps" },
  windows: { permission: "windows", feature: "windows" },
  screen: { permission: "screen", feature: "screen" },
  tasks: { permission: "processes", feature: "processes" },
  files: { permission: "files", feature: "files" },
  clipboard: { permission: "clipboard", feature: "clipboard" },
  sound: { permission: "audio", feature: "audio" },
  lights: { permission: "lights", feature: "lights" },
  power: { permission: "power", feature: null },
};

/** What the agent offers. Some of it may still have to be allowed. */
export function offered(): Tool[] {
  return TOOLS.filter((tool) => {
    const { feature } = NEEDS[tool];
    // Not everybody has lights, so only who may use them hears of it.
    if (tool === "lights") return session.has("lights") && isAllowed(tool);
    return feature ? session.has(feature) : isAllowed(tool);
  });
}

export const permissionFor = (tool: Tool): Permission => NEEDS[tool].permission;
export const isAllowed = (tool: Tool): boolean => session.allows(permissionFor(tool));
export const nameOf = (tool: Tool, text: Text): string => text.tools[tool];
