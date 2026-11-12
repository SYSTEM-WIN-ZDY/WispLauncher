<script setup lang="ts">
import { defineMessages, useVIntl } from '@modrinth/ui'
import { ref } from 'vue'

import AIAssistantPanel from '@/components/ai/AIAssistantPanel.vue'
import AIHistorySidebar from '@/components/ai/AIHistorySidebar.vue'

const { formatMessage } = useVIntl()

const messages = defineMessages({
    title: {
        id: 'app.ai.title',
        defaultMessage: 'AI assistant',
    },
})

const panel = ref<InstanceType<typeof AIAssistantPanel> | null>(null)
const activeId = ref<string | null>(null)

function handleConversationChange(id: string) {
    activeId.value = id
}

function handleSelect(id: string) {
    panel.value?.openConversation(id)
}

function handleNew() {
    panel.value?.startNewChat()
}

function handleDelete(id: string) {
    panel.value?.deleteConversation(id)
}
</script>

<template>
    <main class="ai-page-fixed flex h-full min-h-0 w-full flex-1 bg-surface-1">
        <h1 class="sr-only">{{ formatMessage(messages.title) }}</h1>
        <AIHistorySidebar
            :active-id="activeId"
            @select="handleSelect"
            @delete="handleDelete"
            @new="handleNew"
        />
        <div class="min-w-0 flex-1">
            <AIAssistantPanel ref="panel" @conversation-change="handleConversationChange" />
        </div>
    </main>
</template>

<style>
.app-viewport:has(.ai-page-fixed),
.app-viewport:has(.ai-page-fixed) .page-transition-grid,
.app-viewport:has(.ai-page-fixed) .page-transition-layer {
    height: 100%;
    min-height: 0;
    overflow: hidden;
}
</style>
