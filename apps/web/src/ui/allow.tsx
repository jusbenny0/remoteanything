import type { Permission } from "../protocol/messages.ts";
import { useText } from "../state/text.ts";

/** How to give this device a permission. Only the computer can do that. */
export function Allow({ permission }: { permission: Permission }) {
  const text = useText();
  return (
    <>
      <p>{text.allowFirst}</p>
      <p>
        <code>ractl devices</code>
      </p>
      <p>
        <code>ractl allow ID {permission}</code>
      </p>
    </>
  );
}
