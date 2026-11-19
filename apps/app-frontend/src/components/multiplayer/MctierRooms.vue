<script setup lang="ts">
import { SendIcon } from '@modrinth/assets'
import {
    Admonition,
    Button,
    Card,
    defineMessages,
    injectNotificationManager,
    StyledInput,
    useVIntl,
} from '@modrinth/ui'
import { computed, onUnmounted, ref } from 'vue'

import MctierConsentModal from '@/components/ui/modal/MctierConsentModal.vue'
import {
    connectMctier,
    disconnectMctier,
    getMctierState,
    type MctierRoomConfig,
    type MctierSnapshot,
    sendMctierChat,
} from '@/helpers/mctier'

const { formatMessage } = useVIntl()
const { handleError } = injectNotificationManager()

const messages = defineMessages({
    title: {
        id: 'app.mctier.title',
        defaultMessage: 'MCTier-compatible rooms',
    },
    consentNotice: {
        id: 'app.mctier.consent-notice',
        defaultMessage: 'Review and accept the MCTier notice before connecting to a room.',
    },
    reviewNotice: {
        id: 'app.mctier.review-notice',
        defaultMessage: 'Review notice',
    },
    joinTitle: {
        id: 'app.mctier.join-title',
        defaultMessage: 'Join or create a room',
    },
    serverUrl: {
        id: 'app.mctier.server-url',
        defaultMessage: 'Signaling server',
    },
    playerName: {
        id: 'app.mctier.player-name',
        defaultMessage: 'Player name',
    },
    lobbyName: {
        id: 'app.mctier.lobby-name',
        defaultMessage: 'Lobby name',
    },
    lobbyPassword: {
        id: 'app.mctier.lobby-password',
        defaultMessage: 'Lobby password (optional)',
    },
    virtualIp: {
        id: 'app.mctier.virtual-ip',
        defaultMessage: 'Virtual IP',
    },
    entryMode: {
        id: 'app.mctier.entry-mode',
        defaultMessage: 'Entry mode',
    },
    connect: {
        id: 'app.mctier.connect',
        defaultMessage: 'Connect',
    },
    disconnect: {
        id: 'app.mctier.disconnect',
        defaultMessage: 'Disconnect',
    },
    chatTitle: {
        id: 'app.mctier.chat-title',
        defaultMessage: 'Room chat',
    },
    chatPlaceholder: {
        id: 'app.mctier.chat-placeholder',
        defaultMessage: 'Send a message',
    },
    send: {
        id: 'app.mctier.send',
        defaultMessage: 'Send',
    },
    statusDisconnected: {
        id: 'app.mctier.status-disconnected',
        defaultMessage: 'Disconnected',
    },
    statusConnecting: {
        id: 'app.mctier.status-connecting',
        defaultMessage: 'Connecting',
    },
    statusConnected: {
        id: 'app.mctier.status-connected',
        defaultMessage: 'Connected',
    },
    emptyChat: {
        id: 'app.mctier.empty-chat',
        defaultMessage: 'No messages yet.',
    },
})

const CONSENT_KEY = 'wisp-mctier-consent-version'
const CONSENT_VERSION = '1'

const consentModal = ref<InstanceType<typeof MctierConsentModal>>()
const consentAccepted = ref(
    typeof localStorage !== 'undefined'
        ? localStorage.getItem(CONSENT_KEY) === CONSENT_VERSION
        : false,
)
const snapshot = ref<MctierSnapshot | null>(null)
const busy = ref(false)
const chatDraft = ref('')

const serverUrl = ref('wss://mctiers.pmhs.top:11011')
const playerName = ref('')
const lobbyName = ref('')
const lobbyPassword = ref('')
const virtualIp = ref('10.114.0.2')
const entryMode = ref('join')

const connected = computed(() => snapshot.value?.phase === 'connected')
const statusLabel = computed(() => {
    switch (snapshot.value?.phase) {
        case 'connected':
            return formatMessage(messages.statusConnected)
        case 'connecting':
        case 'awaiting_challenge':
        case 'registering':
            return formatMessage(messages.statusConnecting)
        default:
            return formatMessage(messages.statusDisconnected)
    }
})
const transportLabel = computed(() => {
    const transport = snapshot.value?.transport
    if (!transport) return ''
    const base = transport === 'p2p' ? 'P2P' : 'Central'
    return snapshot.value?.p2pPeers ? `${base} · ${snapshot.value.p2pPeers} peer(s)` : base
})

let pollTimer: ReturnType<typeof setInterval> | undefined

async function refresh() {
    try {
        snapshot.value = await getMctierState()
    } catch (error) {
        handleError(error)
    }
}

function startPolling() {
    stopPolling()
    void refresh()
    pollTimer = setInterval(() => void refresh(), 1000)
}

function stopPolling() {
    if (pollTimer) {
        clearInterval(pollTimer)
        pollTimer = undefined
    }
}

function acceptConsent() {
    localStorage.setItem(CONSENT_KEY, CONSENT_VERSION)
    consentAccepted.value = true
}

async function connect() {
    if (!consentAccepted.value) {
        consentModal.value?.show()
        return
    }
    if (busy.value || connected.value) return
    busy.value = true
    try {
        const config: MctierRoomConfig = {
            serverUrl: serverUrl.value.trim(),
            playerName: playerName.value.trim(),
            lobbyName: lobbyName.value.trim(),
            lobbyPassword: lobbyPassword.value ? lobbyPassword.value : null,
            virtualIp: virtualIp.value.trim(),
            entryMode: entryMode.value,
        }
        await connectMctier(config)
        startPolling()
    } catch (error) {
        handleError(error)
    } finally {
        busy.value = false
    }
}

async function disconnect() {
    if (busy.value) return
    busy.value = true
    try {
        await disconnectMctier()
        stopPolling()
        await refresh()
    } catch (error) {
        handleError(error)
    } finally {
        busy.value = false
    }
}

async function sendChat() {
    const content = chatDraft.value.trim()
    if (!content || !connected.value) return
    chatDraft.value = ''
    try {
        await sendMctierChat(content)
        await refresh()
    } catch (error) {
        handleError(error)
    }
}

onUnmounted(() => stopPolling())
</script>

<template>
    <div class="flex flex-col gap-4">
        <div class="flex items-center justify-between gap-4">
            <h2 class="m-0 text-xl font-semibold text-[var(--color-text-primary)]">
                {{ formatMessage(messages.title) }}
            </h2>
            <div class="flex flex-col items-end gap-0.5">
                <span class="text-sm text-[var(--color-text-tertiary)]">
                    {{ statusLabel }}
                </span>
                <span v-if="transportLabel" class="text-xs text-[var(--color-text-tertiary)]">
                    {{ transportLabel }}
                </span>
            </div>
        </div>

        <Admonition v-if="!consentAccepted" type="info">
            {{ formatMessage(messages.consentNotice) }}
            <Button type="quiet" @click="consentModal?.show()">
                {{ formatMessage(messages.reviewNotice) }}
            </Button>
        </Admonition>

        <Card v-if="!connected" class="!m-0">
            <div class="flex flex-col gap-4">
                <h3 class="m-0 text-base font-semibold text-[var(--color-text-primary)]">
                    {{ formatMessage(messages.joinTitle) }}
                </h3>
                <label class="flex flex-col gap-1">
                    <span class="text-sm text-[var(--color-text-primary)]">
                        {{ formatMessage(messages.serverUrl) }}
                    </span>
                    <StyledInput v-model="serverUrl" />
                </label>
                <div class="flex gap-4">
                    <label class="flex flex-1 flex-col gap-1">
                        <span class="text-sm text-[var(--color-text-primary)]">
                            {{ formatMessage(messages.playerName) }}
                        </span>
                        <StyledInput v-model="playerName" />
                    </label>
                    <label class="flex flex-1 flex-col gap-1">
                        <span class="text-sm text-[var(--color-text-primary)]">
                            {{ formatMessage(messages.lobbyName) }}
                        </span>
                        <StyledInput v-model="lobbyName" />
                    </label>
                </div>
                <div class="flex gap-4">
                    <label class="flex flex-1 flex-col gap-1">
                        <span class="text-sm text-[var(--color-text-primary)]">
                            {{ formatMessage(messages.lobbyPassword) }}
                        </span>
                        <StyledInput v-model="lobbyPassword" type="password" />
                    </label>
                    <label class="flex flex-1 flex-col gap-1">
                        <span class="text-sm text-[var(--color-text-primary)]">
                            {{ formatMessage(messages.virtualIp) }}
                        </span>
                        <StyledInput v-model="virtualIp" />
                    </label>
                </div>
                <div class="flex justify-end">
                    <Button type="colored" color="brand" :disabled="busy" @click="connect">
                        {{ formatMessage(messages.connect) }}
                    </Button>
                </div>
            </div>
        </Card>

        <Card class="!m-0">
            <div class="flex flex-col gap-3">
                <h3 class="m-0 text-base font-semibold text-[var(--color-text-primary)]">
                    {{ formatMessage(messages.chatTitle) }}
                </h3>
                <div class="flex h-64 flex-col gap-2 overflow-y-auto">
                    <p
                        v-if="!snapshot?.chat?.length"
                        class="m-0 text-sm text-[var(--color-text-tertiary)]"
                    >
                        {{ formatMessage(messages.emptyChat) }}
                    </p>
                    <div
                        v-for="(entry, index) in snapshot?.chat ?? []"
                        :key="`${entry.timestamp}-${index}`"
                        class="text-sm text-[var(--color-text-primary)]"
                    >
                        <strong>{{ entry.playerName || entry.from }}:</strong>
                        {{ entry.content }}
                    </div>
                </div>
                <div class="flex gap-2">
                    <StyledInput
                        v-model="chatDraft"
                        :placeholder="formatMessage(messages.chatPlaceholder)"
                        @keydown.enter="sendChat"
                    />
                    <Button
                        type="colored"
                        color="brand"
                        :disabled="!connected || !chatDraft.trim()"
                        @click="sendChat"
                    >
                        <SendIcon />
                        {{ formatMessage(messages.send) }}
                    </Button>
                </div>
                <div v-if="connected" class="flex justify-end">
                    <Button type="outlined" :disabled="busy" @click="disconnect">
                        {{ formatMessage(messages.disconnect) }}
                    </Button>
                </div>
            </div>
        </Card>

        <MctierConsentModal ref="consentModal" @accepted="acceptConsent" />
    </div>
</template>
