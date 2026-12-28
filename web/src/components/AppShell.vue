<script setup lang="ts">
const logo = `${import.meta.env.BASE_URL}girens.svg`;
// What is around every page once a server is connected: where to go, what
// to look for, and what plays.
import { onBeforeUnmount, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import {
    BookOpen,
    Cast,
    Clapperboard,
    Film,
    Headphones,
    MonitorSmartphone,
    Podcast,
    House,
    Images,
    Library,
    ListMusic,
    Menu,
    Music,
    Search,
    Settings,
    Tv,
    X,
} from "@lucide/vue";
import type { Kind } from "@/core/bridge";
import { onRemoteKey } from "@/core/spatial";
import { tv } from "@/core/tv";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import { useRemote } from "@/stores/remote";
import { useSession } from "@/stores/session";
import AccountMenu from "./AccountMenu.vue";
import PlayerBar from "./PlayerBar.vue";
import PlayerPage from "./PlayerPage.vue";
import ProfileDialog from "./ProfileDialog.vue";
import ResumeDialog from "./ResumeDialog.vue";

const session = useSession();
const player = usePlayer();
const remote = useRemote();
const route = useRoute();
const router = useRouter();
const menuOpen = ref(false);
const choosesProfile = ref(false);
const query = ref(typeof route.query.q === "string" ? route.query.q : "");

const icons: Partial<Record<Kind, typeof Film>> = {
    movie: Film,
    show: Tv,
    artist: Music,
    photo: Images,
    clip: Clapperboard,
};

function iconOf(section: { id: string; kind: Kind }) {
    // An Ister server names what a library of sound holds in its id.
    if (section.id.startsWith("podcast-")) return Podcast;
    if (section.id.startsWith("book-") || section.id.startsWith("audiobook-")) return Headphones;
    return icons[section.kind] ?? Library;
}

// The keys of a remote that are about what plays work on every page.
onBeforeUnmount(
    onRemoteKey((key) => {
        if (!player.playing) return false;
        switch (key) {
            case "play":
                if (player.playing.paused) player.playPause();
                return true;
            case "pause":
                if (!player.playing.paused) player.playPause();
                return true;
            case "playPause":
                player.playPause();
                return true;
            case "stop":
                player.stop();
                return true;
            case "forward":
                player.seekBy(30);
                return true;
            case "rewind":
                player.seekBy(-10);
                return true;
            case "next":
                player.next();
                return true;
            case "previous":
                player.previous();
                return true;
            default:
                return false;
        }
    }),
);

// Going back in the browser while the player covers the page leaves the
// player, and what plays goes on in the bar. A link in the player closes
// it before it leads anywhere.
onBeforeUnmount(
    router.beforeEach(() => {
        if (!player.open || !player.playing) return true;
        player.open = false;
        return false;
    }),
);

let typing: ReturnType<typeof setTimeout> | undefined;
watch(query, (text) => {
    clearTimeout(typing);
    typing = setTimeout(() => {
        const q = text.trim();
        if (q) void router.replace({ name: "search", query: { q } });
        else if (route.name === "search") void router.replace({ name: "home" });
    }, 250);
});

watch(
    () => route.fullPath,
    () => {
        menuOpen.value = false;
        if (route.name !== "search") query.value = "";
    },
);
</script>

<template>
    <div class="shell" :class="{ playing: !!player.playing, 'menu-open': menuOpen }">
        <aside class="side" data-tv-group="menu">
            <div class="brand">
                <img :src="logo" alt="" width="30" height="30" />
                <span>Girens</span>
                <button class="icon-button close" :aria-label="t('Close')" @click="menuOpen = false">
                    <X :size="20" />
                </button>
            </div>
            <nav :aria-label="t('Main menu')">
                <RouterLink class="link" :to="{ name: 'home' }">
                    <House :size="20" /> {{ t("Home") }}
                </RouterLink>
                <!-- A television has no bar above its pages: looking for something is a page of its own. -->
                <RouterLink v-if="tv" class="link" :to="{ name: 'search' }">
                    <Search :size="20" /> {{ t("Search") }}
                </RouterLink>
                <div class="heading">{{ t("Libraries") }}</div>
                <RouterLink
                    v-for="section in session.sections"
                    :key="section.id"
                    class="link"
                    :to="{ name: 'library', params: { id: section.id } }"
                >
                    <component :is="iconOf(section)" :size="20" /> {{ section.title }}
                </RouterLink>
                <RouterLink
                    v-for="library in session.comicLibraries"
                    :key="library.id"
                    class="link"
                    :to="{ name: 'comics', params: { library: library.id } }"
                >
                    <BookOpen :size="20" /> {{ library.title }}
                </RouterLink>
                <RouterLink v-if="session.photoConfig?.available" class="link" :to="{ name: 'photos' }">
                    <Images :size="20" /> {{ t("Photos") }}
                </RouterLink>
                <div class="heading">{{ t("More") }}</div>
                <RouterLink class="link" :to="{ name: 'playlists' }">
                    <ListMusic :size="20" /> {{ t("Playlists") }}
                </RouterLink>
                <!-- A television has no button for it above its pages. -->
                <RouterLink v-if="tv && session.server?.canRemote" class="link" :to="{ name: 'devices' }">
                    <MonitorSmartphone :size="20" /> {{ t("Now playing") }}
                    <span v-if="remote.others.length" class="badge">{{ remote.others.length }}</span>
                </RouterLink>
                <RouterLink class="link" :to="{ name: 'settings' }">
                    <Settings :size="20" /> {{ t("Preferences") }}
                </RouterLink>
                <AccountMenu v-if="tv" beside @profile="choosesProfile = true" />
            </nav>
        </aside>
        <button class="scrim" :aria-label="t('Close')" tabindex="-1" @click="menuOpen = false" />

        <header v-if="!tv" class="bar" data-tv-group>
            <button class="icon-button menu-button" :aria-label="t('Main menu')" @click="menuOpen = true">
                <Menu :size="22" />
            </button>
            <label class="search">
                <Search :size="18" />
                <input
                    v-model="query"
                    type="search"
                    :placeholder="t('Search')"
                    :aria-label="t('Search')"
                    @keydown.escape="query = ''"
                />
            </label>
            <div class="at-end">
                <!-- The one button for what plays elsewhere and what there is to play on:
                     in the colour that stands out while another player is steered from here. -->
                <RouterLink
                    v-if="session.server?.canRemote"
                    class="icon-button cast"
                    :class="{ active: !!remote.elsewhere }"
                    :to="{ name: 'devices' }"
                    :aria-label="t('Now playing')"
                    :title="remote.elsewhere ? t('Playing on {name}', { name: remote.elsewhere }) : t('Now playing')"
                >
                    <Cast :size="20" />
                    <span v-if="remote.others.length" class="badge">{{ remote.others.length }}</span>
                </RouterLink>
                <AccountMenu @profile="choosesProfile = true" />
            </div>
        </header>

        <main id="page" class="page" data-tv-group>
            <RouterView v-slot="{ Component, route: shown }">
                <component :is="Component" :key="shown.fullPath.split('?')[0] + session.server?.id" />
            </RouterView>
        </main>

        <PlayerBar v-if="player.playing && !player.open" class="player" />
        <PlayerPage v-if="player.playing && player.open" />
        <ResumeDialog />
        <ProfileDialog v-if="choosesProfile" @close="choosesProfile = false" />
    </div>
</template>

<style scoped>
.shell {
    --page-pad: var(--gap-6);
    height: 100%;
    display: grid;
    grid-template: "side bar" var(--bar-height) "side page" minmax(0, 1fr) "player player" auto / var(--sidebar-width) minmax(0, 1fr);
}

.side {
    grid-area: side;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--surface);
    border-inline-end: 1px solid var(--line);
}

.brand {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    height: var(--bar-height);
    padding-inline: var(--gap-4);
    font-weight: 800;
    font-size: var(--text-l);
    letter-spacing: -0.02em;
}

.close {
    display: none;
    margin-inline-start: auto;
}

nav {
    flex: 1;
    overflow-y: auto;
    padding: var(--gap-2) var(--gap-2) var(--gap-4);
}

.heading {
    padding: var(--gap-4) var(--gap-3) var(--gap-1);
    font-size: var(--text-xs);
    font-weight: 700;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: var(--text-faint);
}

.link {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 40px;
    padding-inline: var(--gap-3);
    border-radius: var(--radius);
    color: var(--text-dim);
    font-weight: 550;
    transition: background var(--quick) var(--ease), color var(--quick) var(--ease);
}

.link:hover {
    background: var(--surface-2);
    color: var(--text);
}

.badge {
    margin-inline-start: auto;
    min-width: 20px;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: var(--on-accent);
    font-size: var(--text-xs);
    font-weight: 700;
    text-align: center;
}

.link.router-link-active {
    background: var(--accent-soft);
    color: var(--accent);
}

.bar {
    grid-area: bar;
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    padding-inline: var(--page-pad);
}

.menu-button {
    display: none;
}

.search {
    flex: 1;
    max-width: 520px;
    display: flex;
    align-items: center;
    gap: var(--gap-2);
    height: 40px;
    padding-inline: var(--gap-3);
    border-radius: var(--radius-pill);
    background: var(--surface);
    border: 1px solid var(--line);
    color: var(--text-dim);
}

.search:focus-within {
    border-color: var(--accent);
    color: var(--text);
}

.search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    outline: none;
}

.at-end {
    margin-inline-start: auto;
    display: flex;
    align-items: center;
    gap: var(--gap-2);
}

.cast {
    position: relative;
}

.cast .badge {
    position: absolute;
    top: 0;
    inset-inline-end: -2px;
    min-width: 18px;
    padding: 0 4px;
}

.page {
    grid-area: page;
    overflow-y: auto;
    padding-bottom: var(--gap-7);
}

.player {
    grid-area: player;
}

.scrim {
    display: none;
}

@media (max-width: 860px) {
    .shell {
        --page-pad: var(--gap-4);
        grid-template: "bar" var(--bar-height) "page" minmax(0, 1fr) "player" auto / minmax(0, 1fr);
    }

    .side {
        position: fixed;
        z-index: 50;
        inset: 0 auto 0 0;
        width: min(300px, 86vw);
        transform: translate(-100%, 0);
        transition: transform 220ms var(--ease);
        box-shadow: var(--shadow);
    }

    .menu-open .side {
        transform: translate(0, 0);
    }

    .menu-open .scrim {
        display: block;
        position: fixed;
        z-index: 49;
        inset: 0;
        background: var(--scrim);
    }

    .close,
    .menu-button {
        display: inline-grid;
    }
}

/* On a television the menu is a strip of icons at the side, that opens
   over the page while the remote is in it; there is no bar above. */
:root[data-tv] .shell {
    grid-template: "side page" minmax(0, 1fr) "player player" auto / var(--rail-width) minmax(0, 1fr);
}

:root[data-tv] .side {
    position: relative;
    z-index: 30;
    width: var(--rail-width);
    overflow: hidden;
    transition: width 160ms var(--ease);
}

:root[data-tv] .side:focus-within {
    width: var(--sidebar-width);
    box-shadow: var(--shadow);
}

:root[data-tv] .brand {
    gap: var(--gap-4);
    padding-inline: calc((var(--rail-width) - 1.875rem) / 2);
}

:root[data-tv] .brand img {
    flex: none;
    width: 1.875rem;
    height: 1.875rem;
}

:root[data-tv] nav {
    width: var(--sidebar-width);
    padding-inline: 0.625rem;
    overflow-x: hidden;
    scrollbar-width: none;
}

:root[data-tv] .side:not(:focus-within) nav {
    width: var(--rail-width);
}

:root[data-tv] .link,
:root[data-tv] nav :deep(.account) {
    min-height: 2.75rem;
    padding-inline: calc((var(--rail-width) - 1.25rem) / 2 - 0.625rem);
    gap: var(--gap-4);
    white-space: nowrap;
    overflow: hidden;
}

:root[data-tv] .link :deep(svg),
:root[data-tv] nav :deep(.account svg) {
    flex: none;
}

:root[data-tv] .link:focus,
:root[data-tv] nav :deep(.account:focus) {
    outline: none;
    background: var(--text);
    color: var(--bg);
}

:root[data-tv] .heading {
    white-space: nowrap;
    transition: opacity 160ms var(--ease);
}

:root[data-tv] .side:not(:focus-within) .heading,
:root[data-tv] .side:not(:focus-within) .badge,
:root[data-tv] .side:not(:focus-within) .brand span {
    opacity: 0;
}
</style>
