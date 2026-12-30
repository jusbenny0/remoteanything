import { Value } from "../state/value.ts";

export interface Spot {
  x: number;
  y: number;
}
interface Size {
  width: number;
  height: number;
}

const CLOSEST = 6;

/** Whether the picture on the screen was brought closer. One finger moves it then. */
export const isClose = new Value(false);

/** Where the picture lies in its view: whole at first, then closer. Lengths are in CSS pixels. */
export class Lens {
  zoom = 1;
  #view: Size = { width: 1, height: 1 };
  #picture: Size = { width: 16, height: 9 };
  /** Middle of the view on the picture, both 0 to 1. */
  #centre: Spot = { x: 0.5, y: 0.5 };

  fit(view: Size, picture: Size): void {
    this.#view = view;
    this.#picture = picture;
    this.#stay();
  }

  /** The picture as it is shown now. */
  get box(): Size & { left: number; top: number } {
    const { width: w, height: h } = this.#view;
    const scale = Math.min(w / this.#picture.width, h / this.#picture.height) * this.zoom;
    const width = this.#picture.width * scale;
    const height = this.#picture.height * scale;
    return { width, height, left: w / 2 - this.#centre.x * width, top: h / 2 - this.#centre.y * height };
  }

  /** What is under this place of the view, both 0 to 1; `null` beside the picture. */
  at({ x, y }: Spot): Spot | null {
    const { left, top, width, height } = this.box;
    const spot = { x: (x - left) / width, y: (y - top) / height };
    return spot.x >= 0 && spot.x <= 1 && spot.y >= 0 && spot.y <= 1 ? spot : null;
  }

  /** The closest place on the picture. */
  near(place: Spot): Spot {
    const { left, top, width, height } = this.box;
    return { x: clamp((place.x - left) / width, 0, 1), y: clamp((place.y - top) / height, 0, 1) };
  }

  pan(dx: number, dy: number): void {
    const { width, height } = this.box;
    this.#centre = { x: this.#centre.x - dx / width, y: this.#centre.y - dy / height };
    this.#stay();
  }

  /** Closer by a factor; what is under this place stays there. */
  magnify(factor: number, { x, y }: Spot): void {
    const before = this.box;
    const spot = { x: (x - before.left) / before.width, y: (y - before.top) / before.height };
    this.zoom = clamp(this.zoom * factor, 1, CLOSEST);
    const { width, height } = this.box;
    this.#centre = {
      x: spot.x + (this.#view.width / 2 - x) / width,
      y: spot.y + (this.#view.height / 2 - y) / height,
    };
    this.#stay();
  }

  /** No empty room beside a picture that could fill it. */
  #stay(): void {
    const { width, height } = this.box;
    const half = (view: number, size: number) => Math.min(0.5, view / 2 / size);
    const x = half(this.#view.width, width);
    const y = half(this.#view.height, height);
    this.#centre = { x: clamp(this.#centre.x, x, 1 - x), y: clamp(this.#centre.y, y, 1 - y) };
  }
}

const clamp = (value: number, min: number, max: number): number => Math.min(max, Math.max(min, value));
