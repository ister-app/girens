<script setup lang="ts">
// What a film or an episode plays with, chosen before it starts: which of
// its files, which sound and which subtitles. Where there is only one, it is
// told all the same, as a line that is not a button: it says what quality
// there is.
import { computed, watch } from "vue";
import { DropdownMenuContent, DropdownMenuItem, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuTrigger } from "reka-ui";
import { AudioLines, Captions, Check, ChevronDown, Film } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import { useSession } from "@/stores/session";

const props = defineProps<{ id: string }>();
const session = useSession();
const player = usePlayer();

const loaded = useLoaded(() => bridge().playChoices(props.id).catch(() => []), [() => props.id, () => session.version]);
const versions = computed(() => loaded.value.value ?? []);
const version = computed(() => versions.value.find((one) => one.selected) ?? versions.value[0]);
const audio = computed(() => version.value?.audioStreams ?? []);
const subtitles = computed(() => version.value?.subtitleStreams ?? []);
const shown = computed(() => versions.value.length > 0);

// What is chosen in the player while this item plays, shows here too.
watch(
    () => player.state,
    () => {
        if (player.current?.id === props.id) void loaded.reload();
    },
);

function choose(change: (version: string) => Promise<void>): void {
    const of = version.value?.id;
    if (!of) return;
    void session.guarded(async () => {
        await change(of);
        await loaded.reload();
    });
}
</script>

<template>
    <div v-if="shown" class="choices">
        <div v-if="versions.length === 1" class="choice fixed">
            <Film :size="18" />
            <span class="words">
                <span class="name">{{ t("Version") }}</span>
                <span class="chosen">{{ version?.title }}</span>
            </span>
        </div>
        <DropdownMenuRoot v-else-if="versions.length > 1">
            <DropdownMenuTrigger class="choice" :aria-label="t('Version')">
                <Film :size="18" />
                <span class="words">
                    <span class="name">{{ t("Version") }}</span>
                    <span class="chosen">{{ version?.title }}</span>
                </span>
                <ChevronDown class="arrow" :size="16" />
            </DropdownMenuTrigger>
            <DropdownMenuPortal>
                <DropdownMenuContent class="menu" align="start" :side-offset="6">
                    <DropdownMenuItem
                        v-for="one in versions"
                        :key="one.id"
                        class="menu-item"
                        :data-state="one.selected ? 'checked' : undefined"
                        @select="choose(() => bridge().chooseVersion(props.id, one.id))"
                    >
                        {{ one.title }}
                        <Check v-if="one.selected" class="tick" :size="16" />
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenuPortal>
        </DropdownMenuRoot>
        <div v-if="audio.length === 1" class="choice fixed">
            <AudioLines :size="18" />
            <span class="words">
                <span class="name">{{ t("Audio") }}</span>
                <span class="chosen">{{ audio[0]?.title }}</span>
            </span>
        </div>
        <DropdownMenuRoot v-else-if="audio.length > 1">
            <DropdownMenuTrigger class="choice" :aria-label="t('Audio')">
                <AudioLines :size="18" />
                <span class="words">
                    <span class="name">{{ t("Audio") }}</span>
                    <span class="chosen">{{ audio.find((one) => one.selected)?.title ?? audio[0]?.title }}</span>
                </span>
                <ChevronDown class="arrow" :size="16" />
            </DropdownMenuTrigger>
            <DropdownMenuPortal>
                <DropdownMenuContent class="menu" align="start" :side-offset="6">
                    <DropdownMenuItem
                        v-for="stream in audio"
                        :key="stream.id"
                        class="menu-item"
                        :data-state="stream.selected ? 'checked' : undefined"
                        @select="choose((of) => bridge().chooseAudioStream(props.id, of, stream.id))"
                    >
                        {{ stream.title }}
                        <Check v-if="stream.selected" class="tick" :size="16" />
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenuPortal>
        </DropdownMenuRoot>
        <DropdownMenuRoot v-if="subtitles.length">
            <DropdownMenuTrigger class="choice" :aria-label="t('Subtitles')">
                <Captions :size="18" />
                <span class="words">
                    <span class="name">{{ t("Subtitles") }}</span>
                    <span class="chosen">{{ subtitles.find((one) => one.selected)?.title ?? t("None") }}</span>
                </span>
                <ChevronDown class="arrow" :size="16" />
            </DropdownMenuTrigger>
            <DropdownMenuPortal>
                <DropdownMenuContent class="menu" align="start" :side-offset="6">
                    <DropdownMenuItem
                        class="menu-item"
                        :data-state="subtitles.some((one) => one.selected) ? undefined : 'checked'"
                        @select="choose((of) => bridge().chooseSubtitleStream(props.id, of, undefined))"
                    >
                        {{ t("None") }}
                        <Check v-if="!subtitles.some((one) => one.selected)" class="tick" :size="16" />
                    </DropdownMenuItem>
                    <DropdownMenuItem
                        v-for="stream in subtitles"
                        :key="stream.id"
                        class="menu-item"
                        :data-state="stream.selected ? 'checked' : undefined"
                        @select="choose((of) => bridge().chooseSubtitleStream(props.id, of, stream.id))"
                    >
                        {{ stream.title }}
                        <Check v-if="stream.selected" class="tick" :size="16" />
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenuPortal>
        </DropdownMenuRoot>
    </div>
</template>

<style scoped>
.choices {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-2);
    margin-top: var(--gap-3);
}

.choice {
    display: inline-flex;
    align-items: center;
    gap: var(--gap-3);
    min-width: 0;
    max-width: 100%;
    min-height: 48px;
    padding: var(--gap-1) var(--gap-4);
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    background: var(--surface-2);
    background: color-mix(in oklab, var(--surface-2) 70%, transparent);
    color: var(--text-dim);
    text-align: start;
    transition: background var(--quick) var(--ease), border-color var(--quick) var(--ease);
}

.choice:hover,
.choice[data-state="open"] {
    background: var(--surface-3);
    border-color: transparent;
}

/* Nothing to choose: told, without the looks of a button. */
.choice.fixed {
    padding-inline: var(--gap-2) var(--gap-3);
    border-color: transparent;
    background: none;
    cursor: default;
    user-select: text;
}

.choice.fixed .chosen {
    max-width: 34ch;
    font-weight: 500;
    color: var(--text-dim);
}

.words {
    display: grid;
    min-width: 0;
    line-height: 1.25;
}

.name {
    font-size: var(--text-xs);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-faint);
}

.chosen {
    max-width: 22ch;
    overflow: hidden;
    font-size: var(--text-m);
    font-weight: 600;
    color: var(--text);
    text-overflow: ellipsis;
    white-space: nowrap;
}

.arrow {
    flex: none;
    transition: transform var(--quick) var(--ease);
}

.choice[data-state="open"] .arrow {
    transform: rotate(180deg);
}

.tick {
    margin-inline-start: auto;
    flex: none;
}

@media (max-width: 560px) {
    .choices {
        flex-direction: column;
    }

    .choice {
        width: 100%;
    }

    .words {
        flex: 1;
    }

    .chosen,
    .choice.fixed .chosen {
        max-width: none;
    }
}
</style>
