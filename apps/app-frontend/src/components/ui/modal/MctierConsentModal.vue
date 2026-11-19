<script setup lang="ts">
import { ExternalIcon } from '@modrinth/assets'
import { Button, defineMessages, NewModal, useVIntl } from '@modrinth/ui'
import { openUrl } from '@tauri-apps/plugin-opener'
import { ref } from 'vue'

const emit = defineEmits<{
    accepted: []
}>()

const { formatMessage } = useVIntl()
const modal = ref<InstanceType<typeof NewModal>>()

const messages = defineMessages({
    title: {
        id: 'app.mctier-consent.title',
        defaultMessage: 'MCTier-compatible rooms',
    },
    intro: {
        id: 'app.mctier-consent.intro',
        defaultMessage:
            'This feature connects to MCTier lobbies using the publicly documented signaling protocol. Please review the following before continuing.',
    },
    source: {
        id: 'app.mctier-consent.source',
        defaultMessage:
            'Based on the MCTier project by 青云制作_彭明航 (MCTier Team). Wisp implements the protocol independently and contains no MCTier source code.',
    },
    sourceLink: {
        id: 'app.mctier-consent.source-link',
        defaultMessage: 'View MCTier project',
    },
    permissions: {
        id: 'app.mctier-consent.permissions',
        defaultMessage:
            'Rooms exchange your nickname, connection identifiers and messages with other members. Follow the room rules and only join lobbies you trust.',
    },
    agree: {
        id: 'app.mctier-consent.agree',
        defaultMessage: 'Agree and continue',
    },
    decline: {
        id: 'app.mctier-consent.decline',
        defaultMessage: 'Not now',
    },
})

function show() {
    modal.value?.show()
}

function accept() {
    modal.value?.hide()
    emit('accepted')
}

function decline() {
    modal.value?.hide()
}

defineExpose({ show })
</script>

<template>
    <NewModal
        ref="modal"
        :header="formatMessage(messages.title)"
        :closable="false"
        max-width="600px"
    >
        <div class="flex flex-col gap-4">
            <p class="m-0 text-sm text-[var(--color-text-primary)]">
                {{ formatMessage(messages.intro) }}
            </p>
            <p class="m-0 text-sm text-[var(--color-text-tertiary)]">
                {{ formatMessage(messages.source) }}
            </p>
            <p class="m-0 text-sm text-[var(--color-text-tertiary)]">
                {{ formatMessage(messages.permissions) }}
            </p>
        </div>
        <template #actions>
            <div class="flex w-full items-center justify-between gap-4">
                <Button type="quiet" @click="openUrl('https://github.com/pmh1314520/MCTier')">
                    <ExternalIcon />
                    {{ formatMessage(messages.sourceLink) }}
                </Button>
                <div class="flex gap-2">
                    <Button type="outlined" @click="decline">
                        {{ formatMessage(messages.decline) }}
                    </Button>
                    <Button type="colored" color="brand" @click="accept">
                        {{ formatMessage(messages.agree) }}
                    </Button>
                </div>
            </div>
        </template>
    </NewModal>
</template>
