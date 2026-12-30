import app from "@phosphor-icons/core/regular/app-window.svg";
import file from "@phosphor-icons/core/regular/file.svg";
import speaker from "@phosphor-icons/core/regular/speaker-hifi.svg";
import back from "@phosphor-icons/core/regular/arrow-u-up-left.svg";
import backspace from "@phosphor-icons/core/regular/backspace.svg";
import bolt from "@phosphor-icons/core/regular/lightning.svg";
import caretDown from "@phosphor-icons/core/regular/caret-down.svg";
import caretLeft from "@phosphor-icons/core/regular/caret-left.svg";
import close from "@phosphor-icons/core/regular/x.svg";
import computer from "@phosphor-icons/core/regular/desktop.svg";
import down from "@phosphor-icons/core/regular/arrow-down.svg";
import edit from "@phosphor-icons/core/regular/pencil-simple.svg";
import enter from "@phosphor-icons/core/regular/arrow-elbow-down-left.svg";
import folder from "@phosphor-icons/core/regular/folder.svg";
import forward from "@phosphor-icons/core/fill/fast-forward-fill.svg";
import fullscreen from "@phosphor-icons/core/regular/corners-out.svg";
import home from "@phosphor-icons/core/regular/house.svg";
import keyboard from "@phosphor-icons/core/regular/keyboard.svg";
import keyboardFill from "@phosphor-icons/core/fill/keyboard-fill.svg";
import left from "@phosphor-icons/core/regular/arrow-left.svg";
import light from "@phosphor-icons/core/regular/lightbulb.svg";
import list from "@phosphor-icons/core/regular/list.svg";
import lock from "@phosphor-icons/core/regular/lock.svg";
import media from "@phosphor-icons/core/regular/music-notes.svg";
import mediaFill from "@phosphor-icons/core/fill/music-notes-fill.svg";
import microphone from "@phosphor-icons/core/fill/microphone-fill.svg";
import mouse from "@phosphor-icons/core/fill/mouse-fill.svg";
import muted from "@phosphor-icons/core/fill/speaker-slash-fill.svg";
import next from "@phosphor-icons/core/fill/skip-forward-fill.svg";
import pause from "@phosphor-icons/core/fill/pause-fill.svg";
import phone from "@phosphor-icons/core/regular/device-mobile.svg";
import play from "@phosphor-icons/core/fill/play-fill.svg";
import playPause from "@phosphor-icons/core/fill/play-pause-fill.svg";
import plus from "@phosphor-icons/core/regular/plus.svg";
import power from "@phosphor-icons/core/regular/power.svg";
import previous from "@phosphor-icons/core/fill/skip-back-fill.svg";
import record from "@phosphor-icons/core/fill/record-fill.svg";
import reload from "@phosphor-icons/core/regular/arrow-clockwise.svg";
import remotes from "@phosphor-icons/core/regular/squares-four.svg";
import remotesFill from "@phosphor-icons/core/fill/squares-four-fill.svg";
import repeat from "@phosphor-icons/core/regular/repeat.svg";
import repeatOne from "@phosphor-icons/core/regular/repeat-once.svg";
import rewind from "@phosphor-icons/core/fill/rewind-fill.svg";
import right from "@phosphor-icons/core/regular/arrow-right.svg";
import search from "@phosphor-icons/core/regular/magnifying-glass.svg";
import send from "@phosphor-icons/core/regular/paper-plane-right.svg";
import settings from "@phosphor-icons/core/regular/gear-six.svg";
import shuffle from "@phosphor-icons/core/regular/shuffle.svg";
import star from "@phosphor-icons/core/regular/star.svg";
import starFill from "@phosphor-icons/core/fill/star-fill.svg";
import stop from "@phosphor-icons/core/fill/stop-fill.svg";
import subtitles from "@phosphor-icons/core/regular/subtitles.svg";
import up from "@phosphor-icons/core/regular/arrow-up.svg";
import volumeHigh from "@phosphor-icons/core/fill/speaker-high-fill.svg";
import volumeLow from "@phosphor-icons/core/fill/speaker-low-fill.svg";
import zoomIn from "@phosphor-icons/core/regular/magnifying-glass-plus.svg";
import zoomOut from "@phosphor-icons/core/regular/magnifying-glass-minus.svg";

export const icons = {
  app,
  file,
  speaker,
  back,
  backspace,
  bolt,
  caretDown,
  caretLeft,
  close,
  computer,
  down,
  edit,
  enter,
  folder,
  forward,
  fullscreen,
  home,
  keyboard,
  keyboardFill,
  left,
  light,
  list,
  lock,
  media,
  mediaFill,
  microphone,
  mouse,
  muted,
  next,
  pause,
  phone,
  play,
  playPause,
  plus,
  power,
  previous,
  record,
  reload,
  remotes,
  remotesFill,
  repeat,
  repeatOne,
  rewind,
  right,
  search,
  send,
  settings,
  shuffle,
  star,
  starFill,
  stop,
  subtitles,
  up,
  volumeHigh,
  volumeLow,
  zoomIn,
  zoomOut,
};
export type IconName = keyof typeof icons;

/** Decoration only: whatever it belongs to carries the name for screen readers. */
export function Icon({ name }: { name: IconName }) {
  return <span class="icon" aria-hidden="true" dangerouslySetInnerHTML={{ __html: icons[name] }} />;
}
