<script setup lang="ts">
// Whose page this is, and what can be done about that: another account, a
// profile, a server, or out.
import { computed } from "vue";
import { useRouter } from "vue-router";
import {
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuPortal,
    DropdownMenuRoot,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "reka-ui";
import { LogOut, Server, Settings, User, Users } from "@lucide/vue";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";

defineProps<{
    /** In the menu at the side, as a television has it: opens beside it. */
    beside?: boolean;
}>();
const emit = defineEmits<{ profile: [] }>();

const session = useSession();
const router = useRouter();
const serverName = computed(() => session.server?.name ?? session.server?.host ?? "Girens");
</script>

<template>
    <DropdownMenuRoot>
        <DropdownMenuTrigger class="account" :class="{ beside }" :aria-label="t('Account')">
            <User :size="beside ? 20 : 18" />
            <span>{{ serverName }}</span>
        </DropdownMenuTrigger>
        <DropdownMenuPortal>
            <DropdownMenuContent class="menu" :align="beside ? 'end' : 'end'" :side="beside ? 'right' : 'bottom'" :side-offset="6">
                <DropdownMenuLabel class="menu-label">
                    {{ session.account?.name }}
                </DropdownMenuLabel>
                <DropdownMenuItem class="menu-item" @select="session.toOverview()">
                    <Users :size="18" /> {{ t("Accounts") }}
                </DropdownMenuItem>
                <DropdownMenuItem v-if="session.account?.kind === 'plex'" class="menu-item" @select="emit('profile')">
                    <User :size="18" /> {{ t("Switch profile") }}
                </DropdownMenuItem>
                <DropdownMenuItem v-if="session.account?.kind === 'plex'" class="menu-item" @select="session.otherServer()">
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
</template>

<style scoped>
.account {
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

/* As one of the lines of the menu at the side. */
.account.beside {
    width: 100%;
    max-width: none;
    height: auto;
    min-height: 2.5rem;
    gap: var(--gap-3);
    border-radius: var(--radius);
    font-size: inherit;
    font-weight: 550;
}

@media (max-width: 860px) {
    .account:not(.beside) span {
        display: none;
    }
}
</style>
