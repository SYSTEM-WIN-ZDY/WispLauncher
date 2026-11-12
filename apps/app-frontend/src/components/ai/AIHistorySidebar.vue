<script setup lang="ts">
import { PlusIcon, TrashIcon } from '@modrinth/assets'
import { defineMessages, useVIntl } from '@modrinth/ui'

import { aiConversations, formatConversationTime } from '@/helpers/ai-conversations'

const props = withDefaults(
    defineProps<{
        /** Id of the conversation the panel is currently showing. */
        activeId?: string | null
    }>(),
    { activeId: null },
)

const emit = defineEmits<{
    (event: 'select' | 'delete', id: string): void
    (event: 'new'): void
}>()

const { formatMessage } = useVIntl()

const messages = defineMessages({
    title: {
        id: 'app.ai.history.title',
        defaultMessage: 'History',
    },
    new: {
        id: 'app.ai.history.new',
        defaultMessage: 'New chat',
    },
    empty: {
        id: 'app.ai.history.empty',
        defaultMessage: 'No conversations yet',
    },
    delete: {
        id: 'app.ai.history.delete',
        defaultMessage: 'Delete conversation',
    },
    unnamed: {
        id: 'app.ai.history.unnamed',
        defaultMessage: 'Unnamed conversation',
    },
})
</script>

<template>
    <aside
        class="flex w-64 shrink-0 flex-col border-r border-surface-4"
        :aria-label="formatMessage(messages.title)"
    >
        <div class="flex shrink-0 items-center gap-2 border-b border-surface-4 px-3 py-2.5">
            <span class="text-xs font-semibold tracking-wide text-[var(--color-text-tertiary)]">
                {{ formatMessage(messages.title) }}
            </span>
            <button
                v-tooltip="formatMessage(messages.new)"
                type="button"
                class="ml-auto grid size-6 place-items-center rounded-md border-0 bg-transparent text-[var(--color-text-tertiary)] transition hover:bg-surface-4 hover:text-[var(--color-text-primary)] focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                :aria-label="formatMessage(messages.new)"
                @click="emit('new')"
            >
                <PlusIcon class="size-3.5" />
            </button>
        </div>

        <nav class="min-h-0 flex-1 overflow-y-auto p-2">
            <p
                v-if="!aiConversations.length"
                class="m-0 px-2 py-4 text-center text-xs text-[var(--color-text-tertiary)]"
            >
                {{ formatMessage(messages.empty) }}
            </p>
            <ul v-else class="m-0 flex list-none flex-col gap-1 p-0">
                <li
                    v-for="conversation in aiConversations"
                    :key="conversation.id"
                    class="group relative"
                >
                    <button
                        type="button"
                        class="flex w-full flex-col gap-0.5 rounded-lg border-0 bg-transparent px-3 py-2 pr-7 text-left transition hover:bg-surface-4 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow"
                        :class="props.activeId === conversation.id ? 'bg-surface-4' : ''"
                        :aria-current="props.activeId === conversation.id ? 'true' : undefined"
                        @click="emit('select', conversation.id)"
                    >
                        <span class="truncate text-sm font-medium text-[var(--color-text-primary)]">
                            {{ conversation.title || formatMessage(messages.unnamed) }}
                        </span>
                        <span class="text-xs text-[var(--color-text-tertiary)]">
                            {{ formatConversationTime(conversation.updatedAt) }}
                        </span>
                    </button>
                    <button
                        v-tooltip="formatMessage(messages.delete)"
                        type="button"
                        class="absolute right-2 top-1/2 grid size-5 -translate-y-1/2 place-items-center rounded border-0 bg-transparent text-[var(--color-text-tertiary)] opacity-0 transition hover:bg-surface-5 hover:text-[var(--color-red)] focus-visible:opacity-100 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-brand-shadow group-hover:opacity-100"
                        :aria-label="formatMessage(messages.delete)"
                        @click="emit('delete', conversation.id)"
                    >
                        <TrashIcon class="size-3" />
                    </button>
                </li>
            </ul>
        </nav>
    </aside>
</template>
