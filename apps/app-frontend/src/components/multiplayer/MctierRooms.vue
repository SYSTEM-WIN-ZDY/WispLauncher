<script setup lang="ts">
import {
    DownloadIcon,
    FileIcon,
    MicrophoneIcon,
    MonitorIcon,
    SendIcon,
    StopCircleIcon,
    UploadIcon,
} from '@modrinth/assets'
import {
    Admonition,
    Button,
    Card,
    defineMessages,
    injectNotificationManager,
    StyledInput,
    Toggle,
    useVIntl,
} from '@modrinth/ui'
import { computed, onUnmounted, ref } from 'vue'

import MctierConsentModal from '@/components/ui/modal/MctierConsentModal.vue'
import { useMctierFiles } from '@/composables/useMctierFiles'
import { useMctierMedia } from '@/composables/useMctierMedia'
import {
    connectMctier,
    disconnectMctier,
    downloadEasytier,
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
    useEasytier: {
        id: 'app.mctier.use-easytier',
        defaultMessage: 'Use EasyTier virtual network',
    },
    useEasytierDesc: {
        id: 'app.mctier.use-easytier-desc',
        defaultMessage:
            'Form a virtual LAN first, so players can connect across networks without the central server.',
    },
    easytierNodes: {
        id: 'app.mctier.easytier-nodes',
        defaultMessage: 'EasyTier nodes (one per line)',
    },
    virtualIpLabel: {
        id: 'app.mctier.virtual-ip-label',
        defaultMessage: 'Virtual IP',
    },
    downloadEasytier: {
        id: 'app.mctier.download-easytier',
        defaultMessage: 'Download EasyTier',
    },
    easytierVersion: {
        id: 'app.mctier.easytier-version',
        defaultMessage: 'Version',
    },
    voiceTitle: {
        id: 'app.mctier.voice-title',
        defaultMessage: 'Voice channel',
    },
    enableVoice: {
        id: 'app.mctier.enable-voice',
        defaultMessage: 'Join voice',
    },
    disableVoice: {
        id: 'app.mctier.disable-voice',
        defaultMessage: 'Leave voice',
    },
    enableScreen: {
        id: 'app.mctier.enable-screen',
        defaultMessage: 'Share screen',
    },
    disableScreen: {
        id: 'app.mctier.disable-screen',
        defaultMessage: 'Stop sharing',
    },
    filesTitle: {
        id: 'app.mctier.files-title',
        defaultMessage: 'File sharing',
    },
    sendFile: {
        id: 'app.mctier.send-file',
        defaultMessage: 'Send a file',
    },
    noFiles: {
        id: 'app.mctier.no-files',
        defaultMessage: 'No incoming files.',
    },
    accept: {
        id: 'app.mctier.accept',
        defaultMessage: 'Accept',
    },
    decline: {
        id: 'app.mctier.decline',
        defaultMessage: 'Decline',
    },
    save: {
        id: 'app.mctier.save',
        defaultMessage: 'Save',
    },
    mediaError: {
        id: 'app.mctier.media-error',
        defaultMessage: 'Media error',
    },
    strategyLabel: {
        id: 'app.mctier.strategy-label',
        defaultMessage: 'Connection mode',
    },
})

const CONSENT_KEY = 'wisp-mctier-consent-version'
const CONSENT_VERSION = '1'
const EASYTIER_VERSION = '2.6.4'

const consentModal = ref<InstanceType<typeof MctierConsentModal>>()
const consentAccepted = ref(
    typeof localStorage !== 'undefined'
        ? localStorage.getItem(CONSENT_KEY) === CONSENT_VERSION
        : false,
)
const snapshot = ref<MctierSnapshot | null>(null)
const busy = ref(false)
const chatDraft = ref('')
const downloadBusy = ref(false)
const fileInput = ref<HTMLInputElement | null>(null)

const serverUrl = ref('wss://mctier.pmhs.top/signaling')
const playerName = ref('')
const lobbyName = ref('')
const lobbyPassword = ref('')
const virtualIp = ref('10.126.126.5')
const useEasytier = ref(true)
const easytierNodes = ref('tcp://public.easytier.cn:11010')

const media = useMctierMedia()
const files = useMctierFiles(() => '')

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
const combinedError = computed(() => media.error.value || files.error.value)
const strategyText = computed(() => {
    const labels: Record<string, string> = {
        direct_ipv6_code: 'IPv6 直连（邀请码）',
        easytier_with_ipv6: 'EasyTier + IPv6 直连',
        easytier_lan: 'EasyTier 虚拟局域网',
        ipv6_code_exchange: 'IPv6 邀请码互联',
        central: '中心服务器',
    }
    return snapshot.value?.strategy
        ? (labels[snapshot.value.strategy] ?? snapshot.value.strategy)
        : ''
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
            entryMode: 'join',
            useEasytier: useEasytier.value,
            easytierNodes: easytierNodes.value
                .split('\n')
                .map((line) => line.trim())
                .filter(Boolean),
            directCode: null,
        }
        await connectMctier(config)
        startPolling()
        const id = snapshot.value?.localIdentity?.clientId
        if (id) media.startPolling(id)
        files.startPolling()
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
        media.teardown()
        files.stopPolling()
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

async function download() {
    downloadBusy.value = true
    try {
        await downloadEasytier(EASYTIER_VERSION)
    } catch (error) {
        handleError(error)
    } finally {
        downloadBusy.value = false
    }
}

function onFileSelected(event: Event) {
    const input = event.target as HTMLInputElement
    const file = input.files?.[0]
    if (file) {
        void file.arrayBuffer().then((buffer) => files.send(file.name, new Uint8Array(buffer)))
    }
    input.value = ''
}

onUnmounted(() => {
    stopPolling()
    media.teardown()
    files.stopPolling()
})
</script>

<template>
    <div class="flex flex-col gap-4">
        <div class="flex items-center justify-between gap-4">
            <h2 class="m-0 text-xl font-semibold text-[var(--color-text-primary)]">
                {{ formatMessage(messages.title) }}
            </h2>
            <div class="flex items-center gap-3">
                <span class="flex items-center gap-1.5 text-sm text-[var(--color-text-tertiary)]">
                    <span
                        class="inline-block size-2 rounded-full"
                        :class="connected ? 'bg-green' : 'bg-[var(--color-text-tertiary)]'"
                    />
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

        <Admonition v-if="combinedError" type="error">
            {{ formatMessage(messages.mediaError) }}: {{ combinedError }}
        </Admonition>

        <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
            <!-- Left column: connection + media + files -->
            <div class="flex flex-col gap-4">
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
                        <div class="grid grid-cols-2 gap-3">
                            <label class="flex flex-col gap-1">
                                <span class="text-sm text-[var(--color-text-primary)]">
                                    {{ formatMessage(messages.playerName) }}
                                </span>
                                <StyledInput v-model="playerName" />
                            </label>
                            <label class="flex flex-col gap-1">
                                <span class="text-sm text-[var(--color-text-primary)]">
                                    {{ formatMessage(messages.lobbyName) }}
                                </span>
                                <StyledInput v-model="lobbyName" />
                            </label>
                        </div>
                        <div class="grid grid-cols-2 gap-3">
                            <label class="flex flex-col gap-1">
                                <span class="text-sm text-[var(--color-text-primary)]">
                                    {{ formatMessage(messages.lobbyPassword) }}
                                </span>
                                <StyledInput v-model="lobbyPassword" type="password" />
                            </label>
                            <label class="flex flex-col gap-1">
                                <span class="text-sm text-[var(--color-text-primary)]">
                                    {{ formatMessage(messages.virtualIp) }}
                                </span>
                                <StyledInput v-model="virtualIp" />
                            </label>
                        </div>
                        <div class="flex flex-col gap-1">
                            <label class="flex items-center gap-2">
                                <Toggle id="mctier-use-easytier" v-model="useEasytier" />
                                <span class="text-sm text-[var(--color-text-primary)]">
                                    {{ formatMessage(messages.useEasytier) }}
                                </span>
                            </label>
                        </div>
                        <label v-if="useEasytier" class="flex flex-col gap-1">
                            <span class="text-sm text-[var(--color-text-primary)]">
                                {{ formatMessage(messages.easytierNodes) }}
                            </span>
                            <StyledInput v-model="easytierNodes" multiline :rows="2" />
                        </label>
                        <div v-if="strategyText" class="flex flex-col gap-0.5">
                            <span class="text-xs text-[var(--color-text-tertiary)]">
                                {{ formatMessage(messages.strategyLabel) }}: {{ strategyText }}
                            </span>
                            <span
                                v-if="snapshot?.easytierIp"
                                class="text-xs text-[var(--color-text-tertiary)]"
                            >
                                {{ formatMessage(messages.virtualIpLabel) }}:
                                {{ snapshot.easytierIp }}
                            </span>
                        </div>
                        <div class="flex flex-wrap justify-end gap-2">
                            <Button type="outlined" :disabled="downloadBusy" @click="download">
                                <DownloadIcon />
                                {{ formatMessage(messages.downloadEasytier) }}
                            </Button>
                            <Button type="colored" color="brand" :disabled="busy" @click="connect">
                                {{ formatMessage(messages.connect) }}
                            </Button>
                        </div>
                    </div>
                </Card>

                <Card v-if="connected" class="!m-0">
                    <div class="flex flex-col gap-3">
                        <div class="flex items-center justify-between gap-2">
                            <h3
                                class="m-0 text-base font-semibold text-[var(--color-text-primary)]"
                            >
                                {{ formatMessage(messages.voiceTitle) }}
                            </h3>
                            <Button type="outlined" :disabled="busy" @click="disconnect">
                                {{ formatMessage(messages.disconnect) }}
                            </Button>
                        </div>
                        <div class="flex flex-wrap gap-2">
                            <Button
                                v-if="!media.voiceEnabled.value"
                                type="outlined"
                                @click="media.enableVoice()"
                            >
                                <MicrophoneIcon />
                                {{ formatMessage(messages.enableVoice) }}
                            </Button>
                            <Button v-else type="outlined" @click="media.disableVoice()">
                                <StopCircleIcon />
                                {{ formatMessage(messages.disableVoice) }}
                            </Button>
                            <Button
                                v-if="!media.screenEnabled.value"
                                type="outlined"
                                @click="media.enableScreen()"
                            >
                                <MonitorIcon />
                                {{ formatMessage(messages.enableScreen) }}
                            </Button>
                            <Button v-else type="outlined" @click="media.disableScreen()">
                                <StopCircleIcon />
                                {{ formatMessage(messages.disableScreen) }}
                            </Button>
                        </div>
                        <div v-if="media.mediaPeers.value.length" class="flex flex-col gap-1">
                            <div
                                v-for="peer in media.mediaPeers.value"
                                :key="peer.playerId"
                                class="flex items-center gap-2 text-sm text-[var(--color-text-tertiary)]"
                            >
                                <span>{{ peer.playerId }}</span>
                                <span v-if="peer.voice">🎤</span>
                                <span v-if="peer.screen">🖥️</span>
                            </div>
                        </div>
                    </div>
                </Card>

                <Card v-if="connected" class="!m-0">
                    <div class="flex flex-col gap-3">
                        <h3 class="m-0 text-base font-semibold text-[var(--color-text-primary)]">
                            {{ formatMessage(messages.filesTitle) }}
                        </h3>
                        <div class="flex items-center gap-2">
                            <Button
                                type="outlined"
                                :disabled="files.sending.value"
                                @click="fileInput?.click()"
                            >
                                <UploadIcon />
                                {{ formatMessage(messages.sendFile) }}
                            </Button>
                            <input
                                ref="fileInput"
                                type="file"
                                class="hidden"
                                @change="onFileSelected"
                            />
                        </div>
                        <p
                            v-if="!files.incoming.value.length"
                            class="m-0 text-sm text-[var(--color-text-tertiary)]"
                        >
                            {{ formatMessage(messages.noFiles) }}
                        </p>
                        <div
                            v-for="file in files.incoming.value"
                            :key="file.id"
                            class="flex items-center gap-2 text-sm text-[var(--color-text-primary)]"
                        >
                            <FileIcon class="h-4 w-4" />
                            <span class="flex-1">{{ file.name }}</span>
                            <span class="text-[var(--color-text-tertiary)]">
                                {{ file.received }}/{{ file.chunks }}
                            </span>
                            <Button
                                v-if="file.status === 'offered'"
                                type="quiet"
                                @click="files.accept(file.id)"
                            >
                                {{ formatMessage(messages.accept) }}
                            </Button>
                            <Button
                                v-if="file.status === 'offered'"
                                type="quiet"
                                @click="files.decline(file.id)"
                            >
                                {{ formatMessage(messages.decline) }}
                            </Button>
                            <Button
                                v-if="file.status === 'complete'"
                                type="quiet"
                                @click="files.save(file.id, file.name)"
                            >
                                {{ formatMessage(messages.save) }}
                            </Button>
                        </div>
                    </div>
                </Card>
            </div>

            <!-- Right column: chat (fills height) -->
            <Card class="!m-0">
                <div class="flex h-full flex-col gap-3">
                    <h3 class="m-0 text-base font-semibold text-[var(--color-text-primary)]">
                        {{ formatMessage(messages.chatTitle) }}
                    </h3>
                    <div class="flex min-h-64 flex-1 flex-col gap-2 overflow-y-auto">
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
                </div>
            </Card>
        </div>

        <MctierConsentModal ref="consentModal" @accepted="acceptConsent" />
    </div>
</template>
