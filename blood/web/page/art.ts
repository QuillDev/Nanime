import { z } from "zod";

export const artwork = z.object({ op: z.literal("art"), key: z.string(), path: z.string().startsWith("/"), w: z.uint32(), h: z.uint32() });

async function load(path: string): Promise<ImageBitmap> {
  const response = await fetch(path, { mode: "same-origin", redirect: "error" });
  if (!response.ok) {
    throw new Error(`Picture ${String(response.status)}`);
  }
  return createImageBitmap(await response.blob());
}

function fill(picture: ImageBitmap, width: number, height: number): ImageData {
  const ink = new OffscreenCanvas(width, height).getContext("2d");
  if (ink === null) {
    throw new Error("No canvas for pictures");
  }
  const scale = Math.max(width / picture.width, height / picture.height);
  const [across, down] = [picture.width * scale, picture.height * scale];
  ink.drawImage(picture, (width - across) / 2, (height - down) / 2, across, down);
  return ink.getImageData(0, 0, width, height);
}

/** The picture filling `w` by `h` points, with whatever sticks out cut off. */
export async function crop({ path, w, h }: z.infer<typeof artwork>): Promise<ImageData> {
  const picture = await load(path);
  const ratio = Math.min(devicePixelRatio, 2);
  try {
    return fill(picture, Math.round(w * ratio), Math.round(h * ratio));
  } finally {
    picture.close();
  }
}
