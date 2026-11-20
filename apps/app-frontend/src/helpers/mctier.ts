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
    easytierIp: string | null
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

export async function getEasytierState(): Promise<EasytierState> {
    return await invoke<EasytierState>('plugin:mctier|get_easytier_state')
}

export async function startEasytier(
    networkName: string,
    networkSecret: string,
    nodes: string[],
): Promise<void> {
    await invoke('plugin:mctier|start_easytier', {
        networkName,
        networkSecret,
        nodes,
    })
}

export async function stopEasytier(): Promise<void> {
    await invoke('plugin:mctier|stop_easytier')
}

export async function downloadEasytier(version: string): Promise<void> {
    await invoke('plugin:mctier|download_easytier', { version })
}
