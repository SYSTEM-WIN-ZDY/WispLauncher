import assert from 'node:assert/strict'
import test from 'node:test'

import type { AIConversation } from './ai-conversations.ts'

const STORAGE_KEY = 'wisp.ai.conversations.v1'
const originalStorageDescriptor = Object.getOwnPropertyDescriptor(globalThis, 'localStorage')

function installMemoryStorage(initial: string | null = null) {
    const values = new Map<string, string>(initial ? [[STORAGE_KEY, initial]] : [])
    Object.defineProperty(globalThis, 'localStorage', {
        configurable: true,
        value: {
            getItem: (key: string) => values.get(key) ?? null,
            setItem: (key: string, value: string) => void values.set(key, value),
        },
    })
    return values
}

function restoreStorage() {
    if (originalStorageDescriptor) {
        Object.defineProperty(globalThis, 'localStorage', originalStorageDescriptor)
    } else {
        delete (globalThis as { localStorage?: Storage }).localStorage
    }
}

/** The store module keeps a module-level ref, so each test imports a fresh instance. */
let importCounter = 0
async function freshStore(initial: string | null = null) {
    installMemoryStorage(initial)
    importCounter += 1
    return await import(`./ai-conversations.ts?case=${importCounter}`)
}

function makeConversation(
    id: string,
    updatedAt: number,
    title = 'Repair an instance',
): AIConversation {
    return {
        id,
        title,
        entries: [
            { role: 'user', content: 'Repair my instance' },
            { role: 'assistant', content: 'Done.' },
        ],
        model: null,
        createdAt: updatedAt - 1000,
        updatedAt,
    }
}

test('upsert replaces the same id and keeps the list newest first', async () => {
    const store = await freshStore()
    const first = makeConversation('a', 1000)
    const second = makeConversation('b', 2000)
    store.upsertAIConversation(first)
    store.upsertAIConversation(second)
    store.upsertAIConversation({ ...second, title: 'Updated' })

    assert.equal(store.aiConversations.value.length, 2)
    assert.deepEqual(
        store.aiConversations.value.map((entry) => entry.id),
        ['b', 'a'],
    )
    assert.equal(store.getAIConversation('b')?.title, 'Updated')
    assert.equal(JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '[]').length, 2)
    restoreStorage()
})

test('remove deletes a conversation and persists the remainder', async () => {
    const store = await freshStore(
        JSON.stringify([makeConversation('a', 1000), makeConversation('b', 2000)]),
    )
    store.removeAIConversation('a')

    assert.deepEqual(
        store.aiConversations.value.map((entry) => entry.id),
        ['b'],
    )
    assert.deepEqual(
        JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '[]').map((c) => c.id),
        ['b'],
    )
    restoreStorage()
})

test('malformed storage falls back to an empty list', async () => {
    const broken = await freshStore('not json')
    assert.equal(broken.aiConversations.value.length, 0)
    const invalid = await freshStore(JSON.stringify([{ id: 42, entries: 'nope' }]))
    assert.equal(invalid.aiConversations.value.length, 0)
    restoreStorage()
})

test('conversationTitle truncates the first user message', async () => {
    const store = await freshStore()
    assert.equal(store.conversationTitle([{ role: 'user', content: '  hi  there ' }]), 'hi there')
    assert.equal(
        store.conversationTitle([{ role: 'user', content: 'x'.repeat(80) }]),
        `${'x'.repeat(40)}…`,
    )
    assert.equal(store.conversationTitle([]), '')
    restoreStorage()
})

test('formatConversationTime maps ages to readable buckets', async () => {
    const store = await freshStore()
    const now = Date.now()
    const subMinute = now - 10_000
    assert.equal(
        store.formatConversationTime(subMinute, 'en'),
        new Intl.DateTimeFormat('en', { hour: '2-digit', minute: '2-digit' }).format(subMinute),
    )
    assert.equal(store.formatConversationTime(now - 5 * 60_000, 'en'), '5 minutes ago')
    assert.equal(store.formatConversationTime(now - 3 * 3_600_000, 'en'), '3 hours ago')
    assert.equal(store.formatConversationTime(now - 2 * 86_400_000, 'en'), '2 days ago')
    assert.equal(
        store.formatConversationTime(now - 30 * 86_400_000, 'en'),
        new Date(now - 30 * 86_400_000).toLocaleDateString('en'),
    )
    restoreStorage()
})
