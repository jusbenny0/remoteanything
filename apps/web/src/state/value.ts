import { useEffect, useReducer } from "preact/hooks";

/** A value that components follow. */
export interface Observable<T> {
  get(): T;
  subscribe(listener: () => void): () => void;
}

export class Value<T> implements Observable<T> {
  #value: T;
  readonly #listeners = new Set<() => void>();

  constructor(value: T) {
    this.#value = value;
  }

  get(): T {
    return this.#value;
  }

  set(value: T): void {
    if (Object.is(value, this.#value)) return;
    this.#value = value;
    for (const listener of [...this.#listeners]) listener();
  }

  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }
}

/** Renders the component again whenever the value changes. */
export function useValue<T>(value: Observable<T>): T {
  const [, render] = useReducer((count: number) => count + 1, 0);
  const rendered = value.get();
  useEffect(() => {
    // It may have changed between rendering and now.
    if (!Object.is(rendered, value.get())) render(null);
    return value.subscribe(() => render(null));
  }, [value]);
  return rendered;
}
