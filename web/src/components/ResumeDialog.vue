<script setup lang="ts">
// Asks where to start what was not watched to its end.
import {
    DialogContent,
    DialogDescription,
    DialogOverlay,
    DialogPortal,
    DialogRoot,
    DialogTitle,
} from "reka-ui";
import { clock } from "@/core/format";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";

const player = usePlayer();
</script>

<template>
    <DialogRoot
        :open="!!player.asksResume"
        @update:open="(open) => !open && player.answerResume(undefined)"
    >
        <DialogPortal>
            <DialogOverlay class="dialog-overlay" />
            <DialogContent class="dialog">
                <DialogTitle class="dialog-title">{{ player.asksResume?.title }}</DialogTitle>
                <DialogDescription class="dialog-text">
                    {{ t("You stopped watching this earlier.") }}
                </DialogDescription>
                <div class="dialog-actions">
                    <button class="button quiet" @click="player.answerResume({ type: 'beginning' })">
                        {{ t("From the beginning") }}
                    </button>
                    <button class="button primary" @click="player.answerResume({ type: 'resume' })">
                        {{ t("Resume from {time}", { time: clock(player.asksResume?.viewOffsetMs ?? 0) }) }}
                    </button>
                </div>
            </DialogContent>
        </DialogPortal>
    </DialogRoot>
</template>
