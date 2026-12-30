import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import { openDraft } from "../editor/draft.ts";
import { reachable } from "../state/app.ts";
import { computer, link, session } from "../state/link.ts";
import { close, go } from "../state/route.ts";
import { useText } from "../state/text.ts";
import { useStatus } from "../state/update.ts";
import { useValue } from "../state/value.ts";
import { useAnswer } from "../tools/answer.ts";
import { Sheet } from "../ui/dialog.tsx";
import type { IconName } from "../ui/icon.tsx";
import { Icon } from "../ui/icon.tsx";
import { Row } from "../ui/list.tsx";
import { Help } from "../ui/help.tsx";
import { PickSheet } from "../ui/pick.tsx";
import { Sure } from "../ui/sure.tsx";

export function Sheets() {
  const text = useText();
  return (
    <>
      <Sheet name="computer" label={session.computer?.name ?? text.computer}>
        <ComputerSheet />
      </Sheet>
      <Sheet name="add" label={text.newRemote}>
        <ul class="list">
          <Row name={text.readyRemotes} picture={<Mark icon="remotes" />} onPress={() => go("remotes/ready")} />
          <Row
            name={text.ownRemote}
            picture={<Mark icon="edit" />}
            onPress={() => {
              openDraft();
              go("edit");
            }}
          />
        </ul>
      </Sheet>
      <Help />
      <PickSheet />
    </>
  );
}

const Mark = ({ icon }: { icon: IconName }) => (
  <span class="list-picture">
    <Icon name={icon} />
  </span>
);

/** What there is to know about the connection, and the way to end it for good. */
function ComputerSheet() {
  const text = useText();
  const state = useValue(link);
  const status = useStatus();
  const delay = useDelay();
  return (
    <>
      <div class="group">
        <Fact label={text.status}>{status}</Fact>
        <Fact label={text.address}>{reachable().join(", ")}</Fact>
        <Fact label={text.delay}>{delay === null ? "–" : `${delay}\u00a0ms`}</Fact>
        {session.has("wake") && session.allows("wake") && <OwnMac />}
        {state.is === "ready" && (
          <Fact label={text.permissions}>
            {[...state.permissions].map((name) => text.permission[name] ?? name).join(", ")}
          </Fact>
        )}
      </div>
      <Sure
        class="button danger"
        label={text.forget}
        ask={text.forgetSure}
        onSure={() => {
          close();
          session.forget();
        }}
      />
    </>
  );
}

/** For another computer that should be able to wake this one. */
function OwnMac() {
  const text = useText();
  const [wake] = useAnswer({ type: "wake.list" }, "wake");
  return wake?.own.length ? <Fact label={text.mac}>{wake.own.join(", ")}</Fact> : null;
}

/** Time to the computer and back, measured every second. */
function useDelay(): number | null {
  const [delay, setDelay] = useState<number | null>(null);
  useEffect(() => {
    const measure = async () => {
      const began = performance.now();
      const answered = await computer()?.alive();
      setDelay(answered ? Math.round(performance.now() - began) : null);
    };
    void measure();
    const timer = setInterval(measure, 1_000);
    return () => clearInterval(timer);
  }, []);
  return delay;
}

function Fact({ label, children }: { label: string; children: ComponentChildren }) {
  return (
    <dl class="row">
      <dt>{label}</dt>
      <dd>{children}</dd>
    </dl>
  );
}
