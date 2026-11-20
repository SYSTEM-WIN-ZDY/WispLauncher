import { type Ref,ref } from 'vue'

import {
    acceptFile,
    getIncomingFiles,
    type IncomingFile,
    sendFile,
    takeFile,
} from '@/helpers/mctier'

/** Handles sending and receiving chunked files over the room P2P transport. */
export function useMctierFiles(downloadDir: () => string) {
    const incoming: Ref<IncomingFile[]> = ref([])
    const sending = ref(false)
    const error = ref<string | null>(null)
    let pollTimer: ReturnType<typeof setInterval> | undefined

    async function poll() {
        try {
            incoming.value = await getIncomingFiles()
        } catch (error_) {
            error.value = String(error_)
        }
    }

    function startPolling() {
        stopPolling()
        void poll()
        pollTimer = setInterval(() => void poll(), 1500)
    }

    function stopPolling() {
        if (pollTimer) {
            clearInterval(pollTimer)
            pollTimer = undefined
        }
    }

    async function send(name: string, bytes: Uint8Array) {
        sending.value = true
        error.value = null
        try {
            await sendFile(name, Array.from(bytes))
            await poll()
        } catch (error_) {
            error.value = String(error_)
        } finally {
            sending.value = false
        }
    }

    async function accept(id: string) {
        try {
            await acceptFile(id, true)
            await poll()
        } catch (error_) {
            error.value = String(error_)
        }
    }

    async function decline(id: string) {
        try {
            await acceptFile(id, false)
            await poll()
        } catch (error_) {
            error.value = String(error_)
        }
    }

    /**
     * Retrieves a completed transfer's bytes and saves them via the browser
     * download mechanism (the Tauri WebView supports anchor downloads).
     */
    async function save(id: string, name: string) {
        try {
            const bytes = await takeFile(id)
            const blob = new Blob([new Uint8Array(bytes)], {
                type: 'application/octet-stream',
            })
            const url = URL.createObjectURL(blob)
            const anchor = document.createElement('a')
            anchor.href = url
            anchor.download = name
            anchor.click()
            URL.revokeObjectURL(url)
        } catch (error_) {
            error.value = String(error_)
        }
    }

    return {
        incoming,
        sending,
        error,
        startPolling,
        stopPolling,
        send,
        accept,
        decline,
        save,
        downloadDir,
    }
}
