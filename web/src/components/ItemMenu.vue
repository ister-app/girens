<script setup lang="ts">
// What can be done with an item, as the entries of a menu.
import { computed, ref } from "vue";
import {
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuSub,
    DropdownMenuSubContent,
    DropdownMenuSubTrigger,
    DropdownMenuPortal,
} from "reka-ui";
import {
    ChevronRight,
    Eye,
    EyeOff,
    ListEnd,
    ListPlus,
    ListMusic,
    Play,
    Plus,
    RefreshCw,
    Shuffle,
} from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { Item } from "@/core/bridge";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import { useSession } from "@/stores/session";
import { useToasts } from "@/stores/toasts";

const props = defineProps<{ item: Item }>();
const emit = defineEmits<{ changed: [] }>();

const player = usePlayer();
const session = useSession();
const toasts = useToasts();
const playlists = ref<Item[]>();

const many = computed(() =>
    ["show", "season", "artist", "album", "playlist"].includes(props.item.kind),
);
const queueable = computed(() => !!player.playing && props.item.kind !== "playlist");
// Who runs an Ister server may have it fetch the details of one item anew.
const refreshes = computed(() => {
    try {
        return session.admin && session.isIster && bridge().hasRefresh(props.item.id);
    } catch {
        return false;
    }
});
const listable = computed(() => props.item.kind !== "playlist" && props.item.kind !== "photo");

async function loadPlaylists(): Promise<void> {
    playlists.value ??= await bridge()
        .playlists()
        .catch(() => []);
}

async function mark(watched: boolean): Promise<void> {
    const done = await session.guarded(() =>
        watched ? bridge().markWatched(props.item.id) : bridge().markUnwatched(props.item.id),
    );
    if (done) {
        session.changed();
        emit("changed");
    }
}

async function refresh(): Promise<void> {
    if (await session.guarded(() => bridge().refreshItem(props.item.id))) {
        toasts.show(t("The server is fetching the details again"));
    }
}

async function addTo(playlist: Item): Promise<void> {
    if (await session.guarded(() => bridge().addToPlaylist(playlist.id, props.item.id))) {
        toasts.show(t("Added to {name}", { name: playlist.title }));
    }
}

async function newPlaylist(): Promise<void> {
    const name = prompt(t("Name of the new playlist"), props.item.title);
    if (!name?.trim()) return;
    if (await session.guarded(() => bridge().createPlaylist(name.trim(), props.item.id))) {
        playlists.value = undefined;
        toasts.show(t("Added to {name}", { name: name.trim() }));
    }
}
</script>

<template>
    <DropdownMenuItem class="menu-item" @select="player.play(item)">
        <Play :size="18" /> {{ t("Play") }}
    </DropdownMenuItem>
    <DropdownMenuItem v-if="many" class="menu-item" @select="player.play(item, true)">
        <Shuffle :size="18" /> {{ t("Shuffle") }}
    </DropdownMenuItem>
    <template v-if="queueable">
        <DropdownMenuItem class="menu-item" @select="player.enqueue(item, true)">
            <ListPlus :size="18" /> {{ t("Play next") }}
        </DropdownMenuItem>
        <DropdownMenuItem class="menu-item" @select="player.enqueue(item, false)">
            <ListEnd :size="18" /> {{ t("Add to queue") }}
        </DropdownMenuItem>
    </template>
    <DropdownMenuSeparator class="menu-separator" />
    <DropdownMenuItem v-if="!item.watched" class="menu-item" @select="mark(true)">
        <Eye :size="18" /> {{ t("Mark as played") }}
    </DropdownMenuItem>
    <DropdownMenuItem
        v-if="item.watched || item.viewOffsetMs > 0 || (item.viewedLeafCount ?? 0) > 0"
        class="menu-item"
        @select="mark(false)"
    >
        <EyeOff :size="18" /> {{ t("Mark as unplayed") }}
    </DropdownMenuItem>
    <DropdownMenuSub v-if="listable" @update:open="(open) => open && loadPlaylists()">
        <DropdownMenuSubTrigger class="menu-item">
            <ListMusic :size="18" /> {{ t("Add to playlist") }}
            <ChevronRight :size="16" style="margin-inline-start: auto" />
        </DropdownMenuSubTrigger>
        <DropdownMenuPortal>
            <DropdownMenuSubContent class="menu" :side-offset="4">
                <DropdownMenuItem class="menu-item" @select="newPlaylist">
                    <Plus :size="18" /> {{ t("New playlist") }}
                </DropdownMenuItem>
                <DropdownMenuSeparator v-if="playlists?.length" class="menu-separator" />
                <DropdownMenuItem
                    v-for="playlist in playlists"
                    :key="playlist.id"
                    class="menu-item"
                    :disabled="playlist.smart"
                    @select="addTo(playlist)"
                >
                    {{ playlist.title }}
                </DropdownMenuItem>
            </DropdownMenuSubContent>
        </DropdownMenuPortal>
    </DropdownMenuSub>
    <DropdownMenuItem v-if="refreshes" class="menu-item" @select="refresh">
        <RefreshCw :size="18" /> {{ t("Fetch details again") }}
    </DropdownMenuItem>
    <slot />
</template>
