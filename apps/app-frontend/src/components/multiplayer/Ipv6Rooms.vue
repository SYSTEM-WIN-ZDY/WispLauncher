<script setup lang="ts">
import {
    Admonition,
    Button,
    Card,
    CopyCode,
    defineMessages,
    injectNotificationManager,
    StyledInput,
    useVIntl,
} from '@modrinth/ui'
import { computed, onUnmounted, ref } from 'vue'

import {
    connectMctier,
    disconnectMctier,
    getMctierState,
    type MctierRoomConfig,
    type MctierSnapshot,
} from '@/helpers/mctier'

const { formatMessage } = useVIntl()
const { handleError } = injectNotificationManager()

const messages = defineMessages({
    title: {
        id: 'app.ipv6.title',
        defaultMessage: 'IPv6 direct connect',
    },
    wispOnly: {
        id: 'app.ipv6.wisp-only',
        defaultMessage:
            'Currently only available in WispLauncher — both players must use WispLauncher to connect this way.',
    },
    myCode: {
        id: 'app.ipv6.my-code',
        defaultMessage: 'Your invite code (send to the other player)',
    },
    peerCode: {
        id: 'app.ipv6.peer-code',
        defaultMessage: "Other player's invite code",
    },
    noPublicIpv6: {
        id: 'app.ipv6.no-public',
        defaultMessage: 'No public IPv6 detected on this network — invite codes are unavailable.',
    },
    playerName: {
        id: 'app.ipv6.player-name',
        defaultMessage: 'Player name',
    },
    connect: {
        id: 'app.ipv6.connect',
        defaultMessage: 'Connect with code',
    },
    disconnect: {
        id: 'app.ipv6.disconnect',
        defaultMessage: 'Disconnect',
    },
    status: {
        id: 'app.ipv6.status',
        defaultMessage: 'Status',
    },
    statusConnected: {
        id: 'app.ipv6.status-connected',
        defaultMessage: 'Connected',
    },
    statusConnecting: {
        id: 'app.ipv6.status-connecting',
        defaultMessage: 'Connecting',
    },
    statusDisconnected: {
        id: 'app.ipv6.status-disconnected',
        defaultMessage: 'Disconnected',
    },
})

const snapshot = ref<MctierSnapshot | null>(null)
const busy = ref(false)
const playerName = ref('')
const peerCode = ref('')

const connected = computed(() => snapshot.value?.phase === 'connected')
const statusText = computed(() => {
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

async function connect() {
    if (busy.value || connected.value || !peerCode.value.trim()) return
    busy.value = true
    try {
        const config: MctierRoomConfig = {
            serverUrl: '',
            playerName: playerName.value.trim(),
            lobbyName: 'ipv6-direct',
            lobbyPassword: null,
            virtualIp: '10.114.0.2',
            entryMode: 'join',
            useEasytier: false,
            easytierNodes: [],
            directCode: peerCode.value.trim(),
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

onUnmounted(() => stopPolling())
</script>

<template>
    <div class="flex flex-col gap-4">
        <div class="flex items-center justify-between gap-4">
            <h2 class="m-0 text-xl font-semibold text-[var(--color-text-primary)]">
                {{ formatMessage(messages.title) }}
            </h2>
            <span class="text-sm text-[var(--color-text-tertiary)]">
                {{ formatMessage(messages.status) }}: {{ statusText }}
            </span>
        </div>

        <Admonition type="info">
            {{ formatMessage(messages.wispOnly) }}
        </Admonition>

        <Card class="!m-0">
            <div class="flex flex-col gap-4">
                <label class="flex flex-col gap-1">
                    <span class="text-sm text-[var(--color-text-primary)]">
                        {{ formatMessage(messages.playerName) }}
                    </span>
                    <StyledInput v-model="playerName" />
                </label>

                <template v-if="snapshot?.publicIpv6 && snapshot?.inviteCode">
                    <label class="flex flex-col gap-1">
                        <span class="text-sm text-[var(--color-text-primary)]">
                            {{ formatMessage(messages.myCode) }}
                        </span>
                        <CopyCode :text="snapshot.inviteCode" />
                    </label>
                </template>
                <Admonition v-else type="warning">
                    {{ formatMessage(messages.noPublicIpv6) }}
                </Admonition>

                <label class="flex flex-col gap-1">
                    <span class="text-sm text-[var(--color-text-primary)]">
                        {{ formatMessage(messages.peerCode) }}
                    </span>
                    <StyledInput v-model="peerCode" placeholder="WISP-XXXX-..." />
                </label>

                <div class="flex justify-end gap-2">
                    <Button
                        v-if="!connected"
                        type="colored"
                        color="brand"
                        :disabled="busy || !peerCode.trim()"
                        @click="connect"
                    >
                        {{ formatMessage(messages.connect) }}
                    </Button>
                    <Button v-else type="outlined" :disabled="busy" @click="disconnect">
                        {{ formatMessage(messages.disconnect) }}
                    </Button>
                </div>
            </div>
        </Card>
    </div>
</template>
