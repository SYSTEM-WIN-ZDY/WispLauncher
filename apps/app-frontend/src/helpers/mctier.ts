import { invoke } from '@tauri-apps/api/core'

export type MctierPhase =
    'disconnected' | 'connecting' | 'awaiting_challenge' | 'registering' | 'connected'

export interface MctierPlayer {
    playerId: string
    playerName: string
}

export interface MctierChatEntry {
    from: string
    playerName: string
    content: string
    timestamp: number
}

export type MctierStrategy =
    'direct_ipv6_code' | 'easytier_with_ipv6' | 'easytier_lan' | 'ipv6_code_exchange' | 'central'

export interface MctierSnapshot {
    phase: MctierPhase
    players: MctierPlayer[]
    localIdentity: { clientId: string; publicKey: string } | null
    lastError: string | null
    chat: MctierChatEntry[]
    transport: 'p2p' | 'central' | null
    transportReason: string | null
    p2pPeers: number
    easytierIp: string | null
    strategy: MctierStrategy | null
    publicIpv6: string | null
    inviteCode: string | null
}

export interface EasytierState {
    status: 'idle' | 'starting' | 'running' | 'error'
    virtualIp: string | null
    networkName: string | null
    error: string | null
    recentOutput: string[]
}

export interface MctierRoomConfig {
    serverUrl: string
    playerName: string
    lobbyName: string
    lobbyPassword: string | null
    virtualIp: string
    entryMode: string
    useEasytier: boolean
    easytierNodes: string[]
    directCode: string | null
}

export interface SignalFrame {
    from: string
    kind: string
    session: string
    payload: string
}

export interface MediaPeer {
    playerId: string
    voice: boolean
    screen: boolean
}

export type FileStatus = 'offered' | 'receiving' | 'complete' | 'failed'

export interface IncomingFile {
    id: string
    from: string
    name: string
    size: number
    chunks: number
    received: number
    hash: string
    status: FileStatus
}

export async function getMctierState(): Promise<MctierSnapshot> {
    return await invoke<MctierSnapshot>('plugin:mctier|mctier_get_state')
}

export async function connectMctier(config: MctierRoomConfig): Promise<void> {
    await invoke('plugin:mctier|mctier_connect', { config })
}

export async function disconnectMctier(): Promise<void> {
    await invoke('plugin:mctier|mctier_disconnect')
}

export async function requestMctierPlayers(): Promise<void> {
    await invoke('plugin:mctier|mctier_request_players')
}

export async function sendMctierChat(content: string): Promise<void> {
    await invoke('plugin:mctier|mctier_send_chat', { content })
}

export async function getEasytierState(): Promise<EasytierState> {
    return await invoke<EasytierState>('plugin:mctier|mctier_get_easytier_state')
}

export async function startEasytier(
    networkName: string,
    networkSecret: string,
    nodes: string[],
): Promise<void> {
    await invoke('plugin:mctier|mctier_start_easytier', {
        networkName,
        networkSecret,
        nodes,
    })
}

export async function stopEasytier(): Promise<void> {
    await invoke('plugin:mctier|mctier_stop_easytier')
}

export async function downloadEasytier(version: string): Promise<void> {
    await invoke('plugin:mctier|mctier_download_easytier', { version })
}

// WebRTC signaling relay
export async function drainSignals(): Promise<SignalFrame[]> {
    return await invoke<SignalFrame[]>('plugin:mctier|mctier_drain_signals')
}

export async function sendSignal(
    to: string,
    kind: string,
    session: string,
    payload: string,
): Promise<void> {
    await invoke('plugin:mctier|mctier_send_signal', { to, kind, session, payload })
}

export async function sendMediaState(kind: string, enabled: boolean): Promise<void> {
    await invoke('plugin:mctier|mctier_send_media_state', { kind, enabled })
}

export async function getMediaPeers(): Promise<MediaPeer[]> {
    return await invoke<MediaPeer[]>('plugin:mctier|mctier_media_peers')
}

// File sharing
export async function sendFile(name: string, bytes: number[]): Promise<string> {
    return await invoke<string>('plugin:mctier|mctier_send_file', { name, bytes })
}

export async function getIncomingFiles(): Promise<IncomingFile[]> {
    return await invoke<IncomingFile[]>('plugin:mctier|mctier_incoming_files')
}

export async function acceptFile(id: string, accepted: boolean): Promise<void> {
    await invoke('plugin:mctier|mctier_accept_file', { id, accepted })
}

export async function takeFile(id: string): Promise<number[]> {
    return await invoke<number[]>('plugin:mctier|mctier_take_file', { id })
}
