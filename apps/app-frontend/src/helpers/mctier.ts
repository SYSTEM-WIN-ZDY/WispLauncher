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

export interface MctierSnapshot {
    phase: MctierPhase
    players: MctierPlayer[]
    localIdentity: { clientId: string; publicKey: string } | null
    lastError: string | null
    chat: MctierChatEntry[]
    transport: 'p2p' | 'central' | null
    transportReason: string | null
    p2pPeers: number
}

export interface MctierRoomConfig {
    serverUrl: string
    playerName: string
    lobbyName: string
    lobbyPassword: string | null
    virtualIp: string
    entryMode: string
}

export async function getMctierState(): Promise<MctierSnapshot> {
    return await invoke<MctierSnapshot>('plugin:mctier|get_state')
}

export async function connectMctier(config: MctierRoomConfig): Promise<void> {
    await invoke('plugin:mctier|connect', { config })
}

export async function disconnectMctier(): Promise<void> {
    await invoke('plugin:mctier|disconnect')
}

export async function requestMctierPlayers(): Promise<void> {
    await invoke('plugin:mctier|request_players')
}

export async function sendMctierChat(content: string): Promise<void> {
    await invoke('plugin:mctier|send_chat', { content })
}
