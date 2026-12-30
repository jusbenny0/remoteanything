import type { Permission } from "../protocol/messages.ts";
import { useText } from "../state/text.ts";

/** How to give this device a permission. Only the computer can do that. */
export function Allow({ permission }: { permission: Permission }) {
  const text = useText();
  const name = text.permission[permission] ?? permission;
  return (
    <>
      <p>{text.allowThere(name.charAt(0).toUpperCase() + name.slice(1))}</p>
      <p>{text.allowWithout}</p>
      <p>
        <code>ractl devices</code>
      </p>
      <p>
        <code>ractl allow ID {permission}</code>
      </p>
    </>
  );
}
