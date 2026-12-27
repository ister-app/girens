<script setup lang="ts">
// A book over the whole page: the text of an epub, or the pages of a comic
// as pictures. Where the user is, is written down as the other
// applications do, so that each goes on where another stopped.
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import { useRouter } from "vue-router";
import { ALargeSmall, ArrowLeft, ChevronLeft, ChevronRight, List, LoaderCircle } from "@lucide/vue";
import { bridge, failureText } from "@/core/bridge";
import type { BookFile, BookInfo, EpubBook } from "@/core/bridge";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";

const EPUB = "ister:v1";
const COMIC = "ister-comic:v1";

const props = defineProps<{ id: string }>();
const router = useRouter();
const session = useSession();

const book = shallowRef<BookInfo>();
const file = shallowRef<BookFile>();
const error = ref<string>();
const loading = ref(true);
const showContents = ref(false);
const textSize = ref(Number(localStorage.getItem("girens.reader.text") ?? 100));

// An epub.
const epub = shallowRef<EpubBook>();
const chapter = ref(0);
const within = ref(0);
const frame = ref<HTMLIFrameElement>();
const page = ref<string>();
let blobs: string[] = [];
let opened = 0;
let startAt: { within: number; fragment?: string } = { within: 0 };

// A comic.
const pages = ref(0);
const at = ref(0);
const picture = ref<string>();
const rightToLeft = computed(() => book.value?.rightToLeft ?? false);

const isEpub = computed(() => file.value?.format === "epub");
const fraction = computed(() => {
    if (isEpub.value) {
        const count = epub.value?.chapters.length ?? 1;
        if (chapter.value === count - 1 && within.value >= 0.98) return 1;
        return (chapter.value + Math.min(1, Math.max(0, within.value))) / count;
    }
    return pages.value > 1 ? at.value / (pages.value - 1) : 1;
});

function position(location: string | undefined, kind: string): Record<string, string> | undefined {
    if (!location?.startsWith(`${kind};`)) return undefined;
    return Object.fromEntries(
        location
            .slice(kind.length + 1)
            .split(";")
            .map((part) => part.split("=", 2) as [string, string])
            .filter((pair) => pair.length === 2),
    );
}

let saving: ReturnType<typeof setTimeout> | undefined;
let unsaved = false;

function save(now = false): void {
    clearTimeout(saving);
    unsaved = true;
    const write = () => {
        if (!unsaved || !book.value) return;
        unsaved = false;
        const pct = fraction.value.toFixed(6);
        const location = isEpub.value
            ? `${EPUB};spine=${encodeURIComponent(epub.value!.chapters[chapter.value].id)};block=0;pct=${pct};scroll=${within.value.toFixed(4)}`
            : `${COMIC};page=${at.value};pct=${pct}`;
        void bridge()
            .setReadingProgress(book.value.item.id, location, fraction.value)
            .catch((failure) => console.warn(failure));
    };
    if (now) write();
    else saving = setTimeout(write, 1500);
}

function resolve(base: string, relative: string): string {
    const url = new URL(relative, `book:/${base}`);
    return decodeURIComponent(url.pathname.replace(/^\//, ""));
}

async function resource(path: string, type?: string): Promise<string> {
    const bytes = await bridge().epubResource(file.value!.id, file.value!.nodeUrl, path);
    const url = URL.createObjectURL(new Blob([new Uint8Array(bytes)], type ? { type } : undefined));
    blobs.push(url);
    return url;
}

function typeOf(path: string): string | undefined {
    const end = path.split(".").pop()?.toLowerCase() ?? "";
    return (
        { css: "text/css", svg: "image/svg+xml", jpg: "image/jpeg", jpeg: "image/jpeg", png: "image/png", gif: "image/gif", webp: "image/webp" } as Record<string, string>
    )[end];
}

function readerStyle(): string {
    const look = getComputedStyle(document.documentElement);
    const of = (name: string) => look.getPropertyValue(name).trim();
    return `
        html { background: ${of("--bg")}; color: ${of("--text")}; font-size: ${textSize.value}%; }
        body { max-width: 42em; margin: 0 auto !important; padding: 2.5em 1.5em 6em !important;
               font-family: Georgia, "Noto Serif", serif; line-height: 1.65; background: transparent !important; color: inherit !important; }
        p, li, div, span, h1, h2, h3, h4, td { color: inherit !important; background: transparent !important; }
        a { color: ${of("--accent")} !important; }
        img, svg, video { max-width: 100%; height: auto; }
    `;
}

async function openChapter(index: number, start: { within: number; fragment?: string } = { within: 0 }): Promise<void> {
    const chapters = epub.value?.chapters;
    if (!chapters?.length) return;
    const mine = ++opened;
    chapter.value = Math.min(chapters.length - 1, Math.max(0, index));
    within.value = start.within;
    startAt = start;
    loading.value = true;
    const path = chapters[chapter.value].path;
    try {
        const bytes = await bridge().epubResource(file.value!.id, file.value!.nodeUrl, path);
        if (mine !== opened) return;
        const text = new TextDecoder().decode(new Uint8Array(bytes));
        const xhtml = new DOMParser().parseFromString(text, "application/xhtml+xml");
        const parsed = xhtml.querySelector("parsererror")
            ? new DOMParser().parseFromString(text, "text/html")
            : xhtml;
        for (const script of [...parsed.querySelectorAll("script")]) script.remove();
        const old = blobs;
        blobs = [];
        const waits: Promise<unknown>[] = [];
        const swap = (element: Element, attribute: string) => {
            const value = element.getAttribute(attribute);
            if (!value || /^(data:|https?:|#)/.test(value)) return;
            const target = resolve(path, value.split("#")[0]);
            waits.push(
                resource(target, typeOf(target))
                    .then((url) => element.setAttribute(attribute, url))
                    .catch(() => element.removeAttribute(attribute)),
            );
        };
        for (const element of parsed.querySelectorAll("img[src], source[src], audio[src], video[src]")) swap(element, "src");
        for (const element of parsed.querySelectorAll("image")) {
            swap(element, element.hasAttribute("href") ? "href" : "xlink:href");
        }
        for (const element of parsed.querySelectorAll("link[rel~='stylesheet'][href]")) swap(element, "href");
        await Promise.all(waits);
        if (mine !== opened) return;
        const style = parsed.createElement("style");
        style.textContent = readerStyle();
        (parsed.head ?? parsed.documentElement).append(style);
        const html = new XMLSerializer().serializeToString(parsed);
        const type = parsed === xhtml ? "application/xhtml+xml" : "text/html";
        page.value = URL.createObjectURL(new Blob([html], { type }));
        blobs.push(page.value);
        for (const url of old) URL.revokeObjectURL(url);
        error.value = undefined;
    } catch (failure) {
        if (mine === opened) error.value = failureText(failure);
    } finally {
        if (mine === opened) loading.value = false;
    }
}

function scroller(): HTMLElement | undefined {
    return frame.value?.contentDocument?.scrollingElement as HTMLElement | undefined;
}

function shown(): void {
    const inside = frame.value?.contentDocument;
    const scrolls = scroller();
    if (!inside || !scrolls) return;
    if (startAt.fragment) inside.getElementById(startAt.fragment)?.scrollIntoView();
    else scrolls.scrollTop = startAt.within * Math.max(0, scrolls.scrollHeight - scrolls.clientHeight);
    inside.addEventListener("scroll", () => {
        const room = scrolls.scrollHeight - scrolls.clientHeight;
        within.value = room > 0 ? scrolls.scrollTop / room : 1;
        save();
    });
    inside.addEventListener("click", (event) => {
        const link = (event.target as Element).closest?.("a[href]");
        if (!link) return;
        event.preventDefault();
        const href = link.getAttribute("href")!;
        if (/^https?:/.test(href)) {
            window.open(href, "_blank", "noopener");
            return;
        }
        const [to, fragment] = href.split("#");
        go(to ? resolve(epub.value!.chapters[chapter.value].path, to) : epub.value!.chapters[chapter.value].path, fragment);
    });
    inside.addEventListener("keydown", key);
}

function go(path: string, fragment?: string): void {
    const index = epub.value?.chapters.findIndex((one) => one.path === path) ?? -1;
    showContents.value = false;
    if (index >= 0) void openChapter(index, { within: 0, fragment });
}

async function showPage(index: number): Promise<void> {
    if (!file.value || index < 0 || index >= pages.value) return;
    at.value = index;
    loading.value = true;
    const found = await bridge()
        .comicPage(file.value.id, file.value.nodeUrl, index, Math.min(2400, Math.round(window.innerWidth * (window.devicePixelRatio || 1))))
        .catch(() => undefined);
    if (at.value !== index) return;
    picture.value = found;
    if (!found) loading.value = false;
    save();
    // The next one is fetched ahead.
    if (index + 1 < pages.value) void bridge().comicPage(file.value.id, file.value.nodeUrl, index + 1, 0).then((url) => {
        if (url) new Image().src = url;
    }).catch(() => {});
}

function turn(steps: number): void {
    if (isEpub.value) {
        const scrolls = scroller();
        if (!scrolls) return;
        const room = scrolls.scrollHeight - scrolls.clientHeight;
        if (steps > 0 && scrolls.scrollTop >= room - 2) void openChapter(chapter.value + 1);
        else if (steps < 0 && scrolls.scrollTop <= 2) {
            if (chapter.value > 0) void openChapter(chapter.value - 1, { within: 1 });
        } else scrolls.scrollBy({ top: steps * scrolls.clientHeight * 0.9, behavior: "smooth" });
    } else void showPage(at.value + steps);
}

function key(event: KeyboardEvent): void {
    const side = rightToLeft.value && !isEpub.value ? -1 : 1;
    switch (event.key) {
        case "ArrowRight":
            turn(side);
            break;
        case "ArrowLeft":
            turn(-side);
            break;
        case "PageDown":
        case " ":
            turn(1);
            break;
        case "PageUp":
            turn(-1);
            break;
        case "Escape":
            close();
            break;
        default:
            return;
    }
    event.preventDefault();
}

function resize(by: number): void {
    textSize.value = Math.min(200, Math.max(70, textSize.value + by));
    localStorage.setItem("girens.reader.text", String(textSize.value));
    if (isEpub.value) void openChapter(chapter.value, { within: within.value });
}

function close(): void {
    save(true);
    session.changed();
    if (window.history.length > 1) router.back();
    else void router.replace({ name: "item", params: { id: props.id } });
}

async function open(): Promise<void> {
    try {
        const info = await bridge().bookInfo(props.id);
        const chosen =
            info?.files.find((one) => one.format === "epub") ?? info?.files.find((one) => one.format !== "other");
        if (!info || !chosen) throw new Error(t("This book cannot be read here"));
        book.value = info;
        file.value = chosen;
        if (chosen.format === "epub") {
            const opened = await bridge().epubOpen(chosen.id, chosen.nodeUrl);
            epub.value = opened;
            const count = opened.chapters.length;
            const saved = position(info.location, EPUB);
            const named = saved?.spine
                ? opened.chapters.findIndex((one) => one.id === decodeURIComponent(saved.spine))
                : -1;
            const whole = Math.min(count - 0.001, Math.max(0, (info.progress ?? 0) * count));
            if (info.finished) await openChapter(0);
            else if (named >= 0) await openChapter(named, { within: Number(saved!.scroll ?? 0) || 0 });
            // Written down by another reader: the part of the book it was at.
            else await openChapter(Math.floor(whole), { within: whole - Math.floor(whole) });
        } else {
            pages.value = await bridge().comicPages(chosen.id, chosen.nodeUrl);
            const saved = Number(position(info.location, COMIC)?.page);
            const start = info.finished
                ? 0
                : Number.isFinite(saved)
                  ? saved
                  : Math.round((info.progress ?? 0) * Math.max(0, pages.value - 1));
            await showPage(Math.min(Math.max(0, start), Math.max(0, pages.value - 1)));
        }
    } catch (failure) {
        error.value = failureText(failure);
        loading.value = false;
    }
}

onMounted(() => {
    window.addEventListener("keydown", key);
    void open();
});
onBeforeUnmount(() => {
    window.removeEventListener("keydown", key);
    if (unsaved) save(true);
    for (const url of blobs) URL.revokeObjectURL(url);
});
watch(() => document.documentElement.dataset.theme, () => isEpub.value && void openChapter(chapter.value, { within: within.value }));
</script>

<template>
    <div class="reader" :class="{ comic: !isEpub }">
        <header class="top">
            <button class="icon-button" :aria-label="t('Back')" @click="close"><ArrowLeft :size="20" /></button>
            <div class="title">{{ book?.item.title }}</div>
            <span class="progress">{{ Math.round(fraction * 100) }}%</span>
            <template v-if="isEpub">
                <button class="icon-button" :aria-label="t('Smaller text')" @click="resize(-10)"><ALargeSmall :size="16" /></button>
                <button class="icon-button" :aria-label="t('Larger text')" @click="resize(10)"><ALargeSmall :size="22" /></button>
                <button class="icon-button" :aria-label="t('Contents')" :aria-pressed="showContents" @click="showContents = !showContents">
                    <List :size="20" />
                </button>
            </template>
            <span v-else class="progress">{{ at + 1 }} / {{ pages }}</span>
        </header>

        <div class="body">
            <p v-if="error" class="notice">{{ error }}</p>
            <template v-else-if="isEpub">
                <iframe
                    v-if="page"
                    ref="frame"
                    :key="page"
                    :src="page"
                    sandbox="allow-same-origin"
                    :title="book?.item.title"
                    @load="shown"
                />
                <nav v-if="showContents && epub" class="contents" :aria-label="t('Contents')">
                    <button
                        v-for="(entry, index) in epub.contents"
                        :key="index"
                        :style="{ paddingInlineStart: `${12 + entry.depth * 16}px` }"
                        :class="{ now: entry.path === epub.chapters[chapter]?.path }"
                        @click="go(entry.path, entry.fragment)"
                    >
                        {{ entry.title }}
                    </button>
                </nav>
            </template>
            <img
                v-else-if="picture"
                :key="picture"
                class="page"
                :src="picture"
                :alt="t('Page {number}', { number: at + 1 })"
                @load="loading = false"
                @error="loading = false"
            />
            <LoaderCircle v-if="loading && !error" class="spin wait" :size="36" />
            <button class="side previous" :aria-label="t('Previous')" @click="turn(rightToLeft && !isEpub ? 1 : -1)">
                <ChevronLeft :size="28" />
            </button>
            <button class="side next" :aria-label="t('Next')" @click="turn(rightToLeft && !isEpub ? -1 : 1)">
                <ChevronRight :size="28" />
            </button>
        </div>
        <div class="bar"><span :style="{ width: `${fraction * 100}%` }" /></div>
    </div>
</template>

<style scoped>
.reader {
    position: fixed;
    inset: 0;
    z-index: 45;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto;
    background: var(--bg);
}

.reader.comic {
    background: #000;
    color: #fff;
    --text: #fff;
    --text-dim: rgb(255 255 255 / 0.75);
    --surface-2: rgb(255 255 255 / 0.14);
}

.top {
    display: flex;
    align-items: center;
    gap: var(--gap-2);
    padding: var(--gap-2) var(--gap-3);
    border-bottom: 1px solid var(--line);
}

.title {
    flex: 1;
    min-width: 0;
    font-weight: 700;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.progress {
    font-size: var(--text-s);
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
    padding-inline: var(--gap-2);
}

.body {
    position: relative;
    min-height: 0;
    display: grid;
    place-items: center;
}

iframe {
    width: 100%;
    height: 100%;
    border: 0;
}

.page {
    max-width: 100%;
    max-height: 100%;
    width: auto;
    height: 100%;
    object-fit: contain;
}

.notice {
    color: var(--text-dim);
    padding: var(--gap-5);
    text-align: center;
}

.wait {
    position: absolute;
}

.side {
    position: absolute;
    top: 50%;
    transform: translate(0, -50%);
    display: grid;
    place-items: center;
    width: 48px;
    height: 96px;
    border-radius: var(--radius);
    color: var(--text-dim);
    opacity: 0.35;
    transition: opacity var(--quick) var(--ease), background var(--quick) var(--ease);
}

.side:hover {
    opacity: 1;
    background: var(--surface-2);
}

.previous {
    left: var(--gap-2);
}

.next {
    right: var(--gap-2);
}

.contents {
    position: absolute;
    inset: 0 0 0 auto;
    width: min(360px, 100%);
    overflow-y: auto;
    display: grid;
    align-content: start;
    padding: var(--gap-2);
    background: var(--surface);
    border-inline-start: 1px solid var(--line);
    box-shadow: var(--shadow);
}

.contents button {
    min-height: 40px;
    padding-block: var(--gap-2);
    padding-inline-end: var(--gap-3);
    border-radius: var(--radius-s);
    text-align: start;
}

.contents button:hover {
    background: var(--surface-2);
}

.contents .now {
    color: var(--accent);
    font-weight: 650;
}

.bar {
    height: 3px;
    background: var(--surface-2);
}

.bar span {
    display: block;
    height: 100%;
    background: var(--accent);
}
</style>
