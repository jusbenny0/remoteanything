import { favourites, toggleFavourite } from "../remotes/catalogue.ts";
import { useText } from "../state/text.ts";
import { useValue } from "../state/value.ts";
import { Icon } from "./icon.tsx";

/** Puts a remote to the front of the list, or back. */
export function Star({ id, name }: { id: string; name: string }) {
  const text = useText();
  const isOn = useValue(favourites).includes(id);
  return (
    <button type="button" class="round star" aria-label={text.favourite(name)} aria-pressed={isOn} onClick={() => toggleFavourite(id)}>
      <Icon name={isOn ? "starFill" : "star"} />
    </button>
  );
}
