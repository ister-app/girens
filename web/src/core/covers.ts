// The pictures of items: where to load one from, in the size it is shown.

import { decode } from "blurhash";
import { bridge } from "./bridge";

const asked = new Map<string, Promise<string | undefined>>();

/** The address of `picture` of the item `id`, for a box of this size in CSS pixels. */
export function coverUrl(
    id: string,
    picture: string,
    width: number,
    height: number,
): Promise<string | undefined> {
    const scale = Math.min(window.devicePixelRatio || 1, 2);
    const w = Math.round(width * scale);
    const h = Math.round(height * scale);
    const key = `${id}|${picture}|${w}x${h}`;
    let found = asked.get(key);
    if (!found) {
        found = bridge()
            .cover(id, picture, w, h)
            .catch(() => undefined);
        asked.set(key, found);
        if (asked.size > 4000) asked.delete(asked.keys().next().value!);
    }
    return found;
}

/** Another server answers other addresses. */
export function forgetCovers(): void {
    asked.clear();
}

const blurs = new Map<string, string>();

/** A few colours of a picture as an image to paint until it is there. */
export function blurUrl(hash: string | undefined): string | undefined {
    if (!hash) return undefined;
    const known = blurs.get(hash);
    if (known) return known;
    try {
        const size = 16;
        const canvas = document.createElement("canvas");
        canvas.width = canvas.height = size;
        const context = canvas.getContext("2d");
        if (!context) return undefined;
        const image = context.createImageData(size, size);
        image.data.set(decode(hash, size, size));
        context.putImageData(image, 0, 0);
        const url = canvas.toDataURL();
        blurs.set(hash, url);
        return url;
    } catch {
        return undefined;
    }
}
