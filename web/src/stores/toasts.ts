// Short messages that come and go at the bottom of the page.

import { defineStore } from "pinia";
import { ref } from "vue";

export interface Toast {
    id: number;
    text: string;
}

export const useToasts = defineStore("toasts", () => {
    const toasts = ref<Toast[]>([]);
    let next = 1;

    function show(text: string): void {
        if (!text || toasts.value.some((toast) => toast.text === text)) return;
        const id = next++;
        toasts.value.push({ id, text });
        setTimeout(() => dismiss(id), 5000);
    }

    function dismiss(id: number): void {
        toasts.value = toasts.value.filter((toast) => toast.id !== id);
    }

    return { toasts, show, dismiss };
});
