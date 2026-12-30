import { link, session } from "../state/link.ts";
import { problemOf } from "../state/release.ts";
import { useText } from "../state/text.ts";
import { install, update, updating } from "../state/update.ts";
import { useValue } from "../state/value.ts";
import { Allow } from "../ui/allow.tsx";

/** The version of the computer. It stands `first` while there is something to do about it, else at the end. */
export function Version({ first = false }: { first?: boolean }) {
  const text = useText();
  const { is } = useValue(link);
  const isUpdating = useValue(updating);
  const now = useValue(update);
  if (!now) return null;
  const { version, available, possible, failed, setup } = now;
  if (first !== !!(isUpdating || available || failed || setup)) return null;
  const isAllowed = is !== "ready" || session.allows("update");
  const begin = (label: string) =>
    possible && isAllowed && (
      <button type="button" class="button main" disabled={is !== "ready"} onClick={() => void install()}>
        {label}
      </button>
    );
  return (
    <div class="group version">
      <div class="row">
        <span>{text.version}</span>
        <span>{version}</span>
      </div>
      {isUpdating ? (
        <div class="row">
          <span>{available ? text.newVersion(available.version) : text.updating}</span>
          <span role="status">{text[isUpdating]}</span>
        </div>
      ) : (
        <>
          {failed && (
            <div class="row">
              <span class="version-failed">{text.updateFailed[problemOf(failed.message)]}</span>
              {!available && begin(text.tryAgain)}
            </div>
          )}
          {available && (
            <div class="row">
              <span>{text.newVersion(available.version)}</span>
              {possible ? begin(failed ? text.tryAgain : text.update) : <span>{text.updateThere}</span>}
            </div>
          )}
          {available && possible && !isAllowed && (
            <div class="version-allow">
              <Allow permission="update" />
            </div>
          )}
          {setup && (
            <div class="row">
              <span>{text.finishThere}</span>
              <code>remoteanything-setup</code>
            </div>
          )}
        </>
      )}
    </div>
  );
}
