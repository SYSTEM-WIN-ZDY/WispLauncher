<script setup lang="ts">
import {
    CheckCircleIcon,
    getLoaderIcon,
    HistoryIcon,
    LeftArrowIcon,
    SparklesIcon,
    StarIcon,
} from '@modrinth/assets'
import {
    Accordion,
    Admonition,
    Badge,
    Button,
    defineMessages,
    injectNotificationManager,
    isVersionTypeMatch,
    LoadingIndicator,
    useVIntl,
} from '@modrinth/ui'
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'

import { get_game_versions } from '@/helpers/metadata.js'

interface GameVersionEntry {
    id: string
    type: string
    releaseTime: string
}

const { formatMessage } = useVIntl()
const { handleError } = injectNotificationManager()
const router = useRouter()

const messages = defineMessages({
    title: {
        id: 'create.instance.version.title',
        defaultMessage: 'Select a game version',
    },
    subtitle: {
        id: 'create.instance.version.subtitle',
        defaultMessage: 'Pick which version of Minecraft to install',
    },
    back: {
        id: 'create.instance.version.back',
        defaultMessage: 'Back',
    },
    releaseGroup: {
        id: 'create.instance.version.group.release',
        defaultMessage: 'Releases',
    },
    snapshotGroup: {
        id: 'create.instance.version.group.snapshot',
        defaultMessage: 'Snapshots',
    },
    foolsGroup: {
        id: 'create.instance.version.group.fools',
        defaultMessage: 'April Fools',
    },
    ancientGroup: {
        id: 'create.instance.version.group.ancient',
        defaultMessage: 'Ancient',
    },
    count: {
        id: 'create.instance.version.count',
        defaultMessage: '{count, plural, one {# version} other {# versions}}',
    },
    loadFailed: {
        id: 'create.instance.version.load-failed',
        defaultMessage: 'Failed to load game versions',
    },
    retry: {
        id: 'create.instance.version.retry',
        defaultMessage: 'Retry',
    },
    latest: {
        id: 'create.instance.version.latest',
        defaultMessage: 'Latest',
    },
})

const loading = ref(true)
const loadFailed = ref(false)
const versions = ref<GameVersionEntry[]>([])
const latestIds = ref<Set<string>>(new Set())

const minecraftIcon = getLoaderIcon('minecraft')

const groups = [
    {
        type: 'release' as const,
        label: messages.releaseGroup,
        icon: CheckCircleIcon,
        iconClass: 'text-[#3fb950]',
    },
    {
        type: 'snapshot' as const,
        label: messages.snapshotGroup,
        icon: StarIcon,
        iconClass: 'text-[#58a6ff]',
    },
    {
        type: 'alpha' as const,
        label: messages.foolsGroup,
        icon: SparklesIcon,
        iconClass: 'text-[#bc8cff]',
    },
    {
        type: 'ancient' as const,
        label: messages.ancientGroup,
        icon: HistoryIcon,
        iconClass: 'text-[#d29922]',
    },
]

const accordionButtonClass =
    'flex w-full items-center bg-transparent border-0 p-0 cursor-pointer transition-colors hover:text-[var(--color-text-primary)]'

const versionGroups = computed(() =>
    groups.map((group) => ({
        ...group,
        entries: versions.value.filter((entry) =>
            isVersionTypeMatch(entry.type, entry.id, group.type),
        ),
    })),
)

async function loadVersions() {
    loading.value = true
    loadFailed.value = false
    try {
        const manifest = (await get_game_versions()) as {
            latest: { release: string; snapshot: string }
            versions: GameVersionEntry[]
        }
        versions.value = manifest.versions
        latestIds.value = new Set([manifest.latest.release, manifest.latest.snapshot])
    } catch (error) {
        loadFailed.value = true
        handleError(error)
    } finally {
        loading.value = false
    }
}

function formatDate(value: string): string {
    const date = new Date(value)
    if (Number.isNaN(date.getTime())) return ''
    return new Intl.DateTimeFormat(undefined, {
        year: 'numeric',
        month: 'short',
        day: 'numeric',
    }).format(date)
}

function selectVersion(versionId: string) {
    void router.push({ path: '/create/custom', query: { version: versionId } })
}

function staggerDelay(index: number, step = 25, cap = 400): number {
    return Math.min(index * step, cap)
}

onMounted(loadVersions)
</script>

<template>
    <div class="box-border flex min-h-full w-full flex-col gap-4 p-6">
        <header class="create-page-appear flex items-start gap-3">
            <Button type="quiet" @click="router.push('/create')">
                <LeftArrowIcon class="size-4" stroke-width="2" />
                {{ formatMessage(messages.back) }}
            </Button>
            <div class="flex flex-col gap-1 pt-1">
                <h1 class="m-0 text-2xl font-bold text-[var(--color-text-primary)]">
                    {{ formatMessage(messages.title) }}
                </h1>
                <p class="m-0 text-sm text-[var(--color-text-tertiary)]">
                    {{ formatMessage(messages.subtitle) }}
                </p>
            </div>
        </header>

        <LoadingIndicator
            v-if="loading && versions.length === 0"
            class="my-16 flex w-full items-center justify-center"
        />

        <Admonition
            v-else-if="loadFailed && versions.length === 0"
            type="critical"
            :header="formatMessage(messages.loadFailed)"
            :show-actions-underneath="true"
        >
            <div class="flex flex-col gap-2">
                <Button type="base" color="brand" @click="loadVersions">
                    {{ formatMessage(messages.retry) }}
                </Button>
            </div>
        </Admonition>

        <main v-else class="flex flex-col gap-3">
            <Accordion
                v-for="(group, groupIdx) in versionGroups"
                :key="group.type"
                class="create-page-stagger"
                :style="{ animationDelay: `${groupIdx * 60}ms` }"
                :open-by-default="group.type === 'release'"
                :button-class="accordionButtonClass"
                :content-class="'pt-2'"
            >
                <template #title>
                    <component
                        :is="group.icon"
                        class="size-6 shrink-0"
                        :class="group.iconClass"
                        stroke-width="2"
                    />
                    <span class="text-lg font-semibold text-[var(--color-text-primary)]">
                        {{ formatMessage(group.label) }}
                    </span>
                    <span class="text-sm text-[var(--color-text-tertiary)]">
                        {{ formatMessage(messages.count, { count: group.entries.length }) }}
                    </span>
                </template>
                <div
                    class="flex flex-col gap-0.5 rounded-xl border border-solid border-surface-4 bg-surface-2 p-2"
                >
                    <button
                        v-for="(entry, rowIdx) in group.entries"
                        :key="entry.id"
                        type="button"
                        class="create-page-stagger flex w-full cursor-pointer items-center gap-3 rounded-lg border-0 bg-transparent px-4 py-3 text-left transition-colors hover:bg-surface-3"
                        :style="{ animationDelay: `${staggerDelay(rowIdx)}ms` }"
                        @click="selectVersion(entry.id)"
                    >
                        <component :is="minecraftIcon" class="size-6 shrink-0 text-[#5eaf45]" />
                        <span class="text-base font-medium text-[var(--color-text-default)]">
                            {{ entry.id }}
                        </span>
                        <Badge
                            v-if="latestIds.has(entry.id)"
                            color="green"
                            :type="formatMessage(messages.latest)"
                        />
                        <span class="ml-auto text-sm text-[var(--color-text-tertiary)]">
                            {{ formatDate(entry.releaseTime) }}
                        </span>
                    </button>
                    <p
                        v-if="group.entries.length === 0"
                        class="m-0 px-4 py-2 text-base text-[var(--color-text-tertiary)]"
                    >
                        —
                    </p>
                </div>
            </Accordion>
        </main>
    </div>
</template>

<style scoped>
.create-page-appear,
.create-page-stagger {
    animation: create-page-fade-slide 0.35s cubic-bezier(0.25, 0.8, 0.3, 1) both;
}

@keyframes create-page-fade-slide {
    from {
        opacity: 0;
        transform: translateY(10px);
    }

    to {
        opacity: 1;
        transform: translateY(0);
    }
}

@media (prefers-reduced-motion: reduce) {
    .create-page-appear,
    .create-page-stagger {
        animation: none;
    }
}
</style>
