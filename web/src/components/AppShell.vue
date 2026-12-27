<script setup lang="ts">
const logo = `${import.meta.env.BASE_URL}girens.svg`;
// What is around every page once a server is connected: where to go, what
// to look for, and what plays.
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import {
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuPortal,
    DropdownMenuRoot,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "reka-ui";
import {
    BookOpen,
    Clapperboard,
    Film,
    Headphones,
    MonitorSmartphone,
    Podcast,
    House,
    Images,
    Library,
    ListMusic,
    LogOut,
    Menu,
    Music,
    Search,
    Server,
    Settings,
    Tv,
    User,
    Users,
    X,
} from "@lucide/vue";
import type { Kind } from "@/core/bridge";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import { useRemote } from "@/stores/remote";
import { useSession } from "@/stores/session";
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

const serverName = computed(() => session.server?.name ?? session.server?.host ?? "Girens");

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
        <aside class="side">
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
                <RouterLink v-if="session.server?.canRemote" class="link" :to="{ name: 'devices' }">
                    <MonitorSmartphone :size="20" /> {{ t("Now playing") }}
                    <span v-if="remote.others.length" class="badge">{{ remote.others.length }}</span>
                </RouterLink>
                <RouterLink class="link" :to="{ name: 'settings' }">
                    <Settings :size="20" /> {{ t("Preferences") }}
                </RouterLink>
            </nav>
        </aside>
        <button class="scrim" :aria-label="t('Close')" tabindex="-1" @click="menuOpen = false" />

        <header class="bar">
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
            <DropdownMenuRoot>
                <DropdownMenuTrigger class="account" :aria-label="t('Account')">
                    <User :size="18" />
                    <span>{{ serverName }}</span>
                </DropdownMenuTrigger>
                <DropdownMenuPortal>
                    <DropdownMenuContent class="menu" align="end" :side-offset="6">
                        <DropdownMenuLabel class="menu-label">
                            {{ session.account?.name }}
                        </DropdownMenuLabel>
                        <DropdownMenuItem class="menu-item" @select="session.toOverview()">
                            <Users :size="18" /> {{ t("Accounts") }}
                        </DropdownMenuItem>
                        <DropdownMenuItem v-if="session.account?.kind === 'plex'" class="menu-item" @select="choosesProfile = true">
                            <User :size="18" /> {{ t("Switch profile") }}
                        </DropdownMenuItem>
                        <DropdownMenuItem
                            v-if="session.account?.kind === 'plex'"
                            class="menu-item"
                            @select="session.otherServer()"
                        >
                            <Server :size="18" /> {{ t("Other server") }}
                        </DropdownMenuItem>
                        <DropdownMenuItem class="menu-item" @select="router.push({ name: 'settings' })">
                            <Settings :size="18" /> {{ t("Preferences") }}
                        </DropdownMenuItem>
                        <DropdownMenuSeparator class="menu-separator" />
                        <DropdownMenuItem class="menu-item" @select="session.signOut()">
                            <LogOut :size="18" /> {{ t("Sign out") }}
                        </DropdownMenuItem>
                    </DropdownMenuContent>
                </DropdownMenuPortal>
            </DropdownMenuRoot>
        </header>

        <main id="page" class="page">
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

.account {
    margin-inline-start: auto;
    display: flex;
    align-items: center;
    gap: var(--gap-2);
    height: 40px;
    max-width: 240px;
    padding-inline: var(--gap-3);
    border-radius: var(--radius-pill);
    color: var(--text-dim);
    font-weight: 600;
    font-size: var(--text-s);
}

.account span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.account:hover,
.account[data-state="open"] {
    background: var(--surface-2);
    color: var(--text);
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
        translate: -100% 0;
        transition: translate 220ms var(--ease);
        box-shadow: var(--shadow);
    }

    .menu-open .side {
        translate: 0 0;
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

    .account span {
        display: none;
    }
}
</style>
