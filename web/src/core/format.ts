// How times and counts are written.

import type { Item } from "./bridge";
import { n, t } from "@/i18n";

/** `1:02:03` or `2:03`. */
export function clock(ms: number): string {
    const total = Math.max(0, Math.floor(ms / 1000));
    const hours = Math.floor(total / 3600);
    const minutes = Math.floor((total % 3600) / 60);
    const seconds = String(total % 60).padStart(2, "0");
    return hours > 0
        ? `${hours}:${String(minutes).padStart(2, "0")}:${seconds}`
        : `${minutes}:${seconds}`;
}

/** `1 h 42 min`. */
export function length(ms: number | undefined): string {
    if (!ms) return "";
    const minutes = Math.round(ms / 60000);
    if (minutes < 60) return t("{count} min", { count: Math.max(1, minutes) });
    const rest = minutes % 60;
    const hours = t("{count} h", { count: Math.floor(minutes / 60) });
    return rest ? `${hours} ${t("{count} min", { count: rest })}` : hours;
}

/** What a device runs on, as its maker writes it: `iOS`, `Android`. */
export function platformName(platform: string): string {
    const lower = platform.toLowerCase();
    const known: Record<string, string> = { ios: "iOS", ipados: "iPadOS", macos: "macOS", tvos: "tvOS", webos: "webOS" };
    return known[lower] ?? lower.charAt(0).toUpperCase() + lower.slice(1);
}

/** The line under the title of a tile. */
export function subtitleOf(item: Item): string {
    switch (item.kind) {
        case "episode":
            return [item.grandparentTitle, item.seasonEpisode?.toUpperCase()].filter(Boolean).join(" · ");
        case "season":
            return item.parentTitle ?? "";
        case "album":
            return [item.parentTitle, item.year].filter(Boolean).join(" · ");
        case "track":
            return item.grandparentTitle ?? item.parentTitle ?? "";
        case "show":
            return item.childCount
                ? n("{count} season", "{count} seasons", item.childCount)
                : String(item.year ?? "");
        case "playlist":
            return item.leafCount ? n("{count} item", "{count} items", item.leafCount) : "";
        default:
            return item.year ? String(item.year) : "";
    }
}

/** The title of a tile: an episode is told by its own name. */
export function titleOf(item: Item): string {
    return item.title;
}

/** How far the user is in an item, 0–1; nothing for what was not begun. */
export function progressOf(item: Item): number | undefined {
    // Of a book the server tells how far the user is in all of it.
    if (item.wholeProgress !== undefined && item.wholeProgress !== null) {
        return item.wholeProgress > 0 ? Math.min(1, item.wholeProgress) : undefined;
    }
    if (item.durationMs && item.viewOffsetMs > 0) {
        return Math.min(1, item.viewOffsetMs / item.durationMs);
    }
    if (item.leafCount && item.viewedLeafCount && item.viewedLeafCount < item.leafCount) {
        return item.viewedLeafCount / item.leafCount;
    }
    return undefined;
}

/** Whether a tile is wide, square or a poster. */
export function shapeOf(item: Item): "poster" | "square" | "wide" {
    // A book of an Ister server is an album to the core, but has a cover
    // that stands upright.
    if (item.id.startsWith("book-")) return "poster";
    switch (item.kind) {
        case "artist":
        case "album":
        case "track":
        case "playlist":
        case "photo":
            return "square";
        case "clip":
            return "wide";
        default:
            return "poster";
    }
}
