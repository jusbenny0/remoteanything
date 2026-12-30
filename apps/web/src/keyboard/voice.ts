import { language } from "../state/text.ts";

interface Recognition {
  lang: string;
  continuous: boolean;
  onresult: ((event: { resultIndex: number; results: ArrayLike<ArrayLike<{ transcript: string }> & { isFinal: boolean }> }) => void) | null;
  onend: (() => void) | null;
  onerror: ((event: { error: string }) => void) | null;
  start(): void;
  abort(): void;
}
type Kind = new () => Recognition;
const browser = globalThis as { SpeechRecognition?: Kind; webkitSpeechRecognition?: Kind };
const Recognizer = browser.SpeechRecognition ?? browser.webkitSpeechRecognition;

/** Some browsers have none; the keyboard of the phone usually has its own. */
export const canListen = Recognizer !== undefined;

/** Passes on what was said until it is stopped or nobody speaks. Returns how to stop it. */
export function listen(heard: (text: string) => void, ended: (error: string | null) => void): () => void {
  const recognition = new Recognizer!();
  const own = navigator.languages.find((name) => name.startsWith(language()));
  recognition.lang = own ?? language();
  recognition.continuous = true;
  let problem: string | null = null;
  recognition.onresult = ({ resultIndex, results }) => {
    for (let i = resultIndex; i < results.length; i++) {
      const result = results[i]!;
      if (result.isFinal) heard(result[0]!.transcript.trim());
    }
  };
  recognition.onerror = ({ error }) => {
    // Silence is not a failure, and stopping reports one as well.
    if (error !== "no-speech" && error !== "aborted") problem = error;
  };
  recognition.onend = () => ended(problem);
  recognition.start();
  return () => {
    recognition.onresult = recognition.onend = null;
    recognition.abort();
  };
}
