import { onUnmounted, type Ref,ref } from 'vue'

import {
    drainSignals,
    getMediaPeers,
    type MediaPeer,
    sendMediaState,
    sendSignal,
    type SignalFrame,
} from '@/helpers/mctier'

/**
 * WebRTC voice/screen handling for MCTier rooms.
 *
 * Media itself stays in the WebView (getUserMedia / getDisplayMedia). Rust
 * only relays opaque SDP/ICE payloads between peers via the P2P transport.
 * Each (peer, kind) pair gets one RTCPeerConnection identified by `session`.
 */
export function useMctierMedia() {
    const voiceEnabled = ref(false)
    const screenEnabled = ref(false)
    const mediaPeers: Ref<MediaPeer[]> = ref([])
    const error = ref<string | null>(null)

    const localStreams: Record<string, MediaStream | undefined> = {}
    const connections = new Map<string, RTCPeerConnection>()
    let pollTimer: ReturnType<typeof setInterval> | undefined
    let localId = ''
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const pendingCandidates = new Map<string, any[]>()

    function sessionKey(peer: string, kind: string) {
        return `${kind}:${peer}`
    }

    function parseSession(session: string) {
        const [kind, peer] = session.split(':')
        return { kind, peer }
    }

    function makeConnection(peer: string, kind: string): RTCPeerConnection {
        const key = sessionKey(peer, kind)
        const existing = connections.get(key)
        if (existing) return existing
        const pc = new RTCPeerConnection({
            iceServers: [
                { urls: 'stun:stun.l.google.com:19302' },
                { urls: 'stun:stun.services.mozilla.com' },
            ],
        })
        pc.onicecandidate = (event) => {
            if (event.candidate) {
                void sendSignal(peer, kind, key, JSON.stringify(event.candidate.toJSON())).catch(
                    (error_) => {
                        error.value = String(error_)
                    },
                )
            }
        }
        const stream = localStreams[kind]
        if (stream) {
            for (const track of stream.getTracks()) {
                pc.addTrack(track, stream)
            }
        }
        void key;
        pc.ontrack = (event) => {
            // Attach the remote stream to a hidden audio/video element.
            const remoteKey = `remote-${key}`
            let element = document.getElementById(remoteKey) as HTMLMediaElement | null
            if (!element) {
                element = document.createElement(kind === 'screen' ? 'video' : 'audio')
                element.id = remoteKey
                element.autoplay = true
                if (kind === 'screen') {
                    element.muted = true
                    element.style.display = 'none'
                }
                document.body.appendChild(element)
            }
            element.srcObject = event.streams[0]
        }
        connections.set(key, pc)
        return pc
    }

    async function handleSignal(frame: SignalFrame) {
        if (!frame.payload || frame.from === localId) return
        const { kind } = parseSession(frame.session)
        if (kind !== 'voice' && kind !== 'screen') return
        const pc = makeConnection(frame.from, kind)
        try {
            if (frame.payload.startsWith('{')) {
                const data = JSON.parse(frame.payload) as {
                    type?: string
                    candidate?: string
                }
                if (data.type === 'offer' || data.type === 'answer') {
                    await pc.setRemoteDescription(data as RTCSessionDescriptionInit)
                    // Apply any ICE candidates that arrived before the SDP.
                    const queued = pendingCandidates.get(frame.session) ?? []
                    for (const candidate of queued) {
                        await pc.addIceCandidate(candidate)
                    }
                    pendingCandidates.delete(frame.session)
                    if (data.type === 'offer') {
                        const answer = await pc.createAnswer()
                        await pc.setLocalDescription(answer)
                        await sendSignal(
                            frame.from,
                            kind,
                            frame.session,
                            JSON.stringify(pc.localDescription),
                        )
                    }
                } else if (data.candidate) {
                    if (pc.remoteDescription) {
                        await pc.addIceCandidate(data as RTCIceCandidateInit)
                    } else {
                        const list = pendingCandidates.get(frame.session) ?? []
                        list.push(data)
                        pendingCandidates.set(frame.session, list)
                    }
                }
            }
        } catch (error_) {
            error.value = String(error_)
        }
    }

    async function poll() {
        try {
            const frames = await drainSignals()
            for (const frame of frames) {
                await handleSignal(frame)
            }
            mediaPeers.value = await getMediaPeers()
        } catch (error_) {
            error.value = String(error_)
        }
    }

    function startPolling(id: string) {
        localId = id
        stopPolling()
        void poll()
        pollTimer = setInterval(() => void poll(), 1200)
    }

    function stopPolling() {
        if (pollTimer) {
            clearInterval(pollTimer)
            pollTimer = undefined
        }
    }

    async function enable(kind: 'voice' | 'screen') {
        try {
            error.value = null
            const stream =
                kind === 'voice'
                    ? await navigator.mediaDevices.getUserMedia({
                          audio: true,
                      })
                    : await navigator.mediaDevices.getDisplayMedia({
                          video: true,
                          audio: false,
                      })
            localStreams[kind] = stream
            for (const peer of mediaPeers.value) {
                const pc = makeConnection(peer.playerId, kind)
                const offer = await pc.createOffer()
                await pc.setLocalDescription(offer)
                await sendSignal(
                    peer.playerId,
                    kind,
                    sessionKey(peer.playerId, kind),
                    JSON.stringify(pc.localDescription),
                )
            }
            await sendMediaState(kind, true)
            if (kind === 'voice') voiceEnabled.value = true
            else screenEnabled.value = true
        } catch (error_) {
            error.value = String(error_)
        }
    }

    function disable(kind: 'voice' | 'screen') {
        const stream = localStreams[kind]
        if (stream) {
            for (const track of stream.getTracks()) track.stop()
            localStreams[kind] = undefined
        }
        for (const [key, pc] of connections) {
            if (key.startsWith(`${kind}:`)) {
                pc.close()
                connections.delete(key)
            }
        }
        void sendMediaState(kind, false).catch((error_) => {
            error.value = String(error_)
        })
        if (kind === 'voice') voiceEnabled.value = false
        else screenEnabled.value = false
    }

    function teardown() {
        stopPolling()
        disable('voice')
        disable('screen')
    }

    onUnmounted(teardown)

    return {
        voiceEnabled,
        screenEnabled,
        mediaPeers,
        error,
        startPolling,
        stopPolling,
        enableVoice: () => enable('voice'),
        enableScreen: () => enable('screen'),
        disableVoice: () => disable('voice'),
        disableScreen: () => disable('screen'),
    }
}
