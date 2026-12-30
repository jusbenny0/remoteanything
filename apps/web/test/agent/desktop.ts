import { crc32, deflateSync } from "node:zlib";

type Colour = [number, number, number];

/** A plain picture of a desktop as PNG, with a dot where the pointer is. */
export function desktop(width: number, height: number, pointer: { x: number; y: number }): Buffer {
  const line = width * 3 + 1;
  const pixels = Buffer.alloc(line * height);
  const fill = (x: number, y: number, w: number, h: number, colour: Colour) => {
    for (let row = Math.max(0, Math.round(y * height)); row < Math.min(height, (y + h) * height); row++) {
      for (let column = Math.max(0, Math.round(x * width)); column < Math.min(width, (x + w) * width); column++) {
        pixels.set(colour, row * line + 1 + column * 3);
      }
    }
  };
  fill(0, 0, 1, 1, [39, 67, 94]);
  fill(0, 0.95, 1, 0.05, [24, 30, 38]);
  for (let i = 0; i < 5; i++) fill(0.01 + i * 0.03, 0.96, 0.02, 0.03, [240, 201, 135]);
  fill(0.12, 0.1, 0.62, 0.74, [245, 245, 243]);
  fill(0.12, 0.1, 0.62, 0.05, [210, 212, 214]);
  for (let i = 0; i < 12; i++) fill(0.18, 0.2 + i * 0.05, 0.3 + ((i * 7) % 5) * 0.045, 0.014, [96, 100, 106]);
  fill(pointer.x - 0.006, pointer.y - 0.01, 0.012, 0.02, [194, 65, 12]);

  const chunk = (type: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const ends = Buffer.alloc(8);
    ends.writeUInt32BE(data.length, 0);
    ends.writeUInt32BE(crc32(body), 4);
    return Buffer.concat([ends.subarray(0, 4), body, ends.subarray(4)]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 13, 10, 26, 10]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(pixels, { level: 1 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}
