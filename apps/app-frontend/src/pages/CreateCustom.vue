<script setup lang="ts">
import { CheckIcon, DownloadIcon, getLoaderIcon, LeftArrowIcon } from '@modrinth/assets'
import {
    Accordion,
    Admonition,
    Badge,
    Button,
    defaultInstanceName,
    defineMessages,
    formatLoaderLabel,
    injectNotificationManager,
    LoadingIndicator,
    StyledInput,
    useVIntl,
} from '@modrinth/ui'
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { trackEvent } from '@/helpers/analytics'
import { install_create_instance, type InstallCreateInstanceRequest } from '@/helpers/install'
import { list } from '@/helpers/instance'
import { get_loader_versions } from '@/helpers/metadata.js'

interface LoaderVersionEntry {
    id: string
    stable: boolean
}

interface LoaderSection {
    key: string
    apiName: string
}

const MAIN_LOADERS: LoaderSection[] = [
    { key: 'fabric', apiName: 'fabric' },
    { key: 'neoforge', apiName: 'neo' },
    { key: 'neobric', apiName: 'neobric' },
    { key: 'forge', apiName: 'forge' },
    { key: 'quilt', apiName: 'quilt' },
    { key: 'optifine', apiName: 'optifine' },
]

const OTHER_LOADERS: LoaderSection[] = [
    { key: 'cleanroom', apiName: 'cleanroom' },
    { key: 'lite_loader', apiName: 'lite_loader' },
    { key: 'legacy_fabric', apiName: 'legacy_fabric' },
    { key: 'babric', apiName: 'babric' },
]

/** Map instance loader keys to the icon names known to `getLoaderIcon`. */
const LOADER_ICON_KEYS: Record<string, string> = {
    fabric: 'fabric',
    neoforge: 'neoforge',
    neobric: 'neoforge',
    forge: 'forge',
    quilt: 'quilt',
    optifine: 'optifine',
    cleanroom: 'minecraft',
    lite_loader: 'liteloader',
    legacy_fabric: 'legacy-fabric',
    babric: 'babric',
}

/** Brand tints for the monochrome `currentColor` loader icons (the Quilt icon is colored). */
const LOADER_ICON_TINTS: Record<string, string> = {
    fabric: 'text-[#00a5eb]',
    neoforge: 'text-[#9f67e0]',
    neobric: 'text-[#e8a33d]',
    forge: 'text-[#e8a33d]',
    optifine: 'text-[#4a90d9]',
    cleanroom: 'text-[#5eaf45]',
    legacy_fabric: 'text-[#1f6fb2]',
    babric: 'text-[#d6336c]',
}

function loaderIcon(key: string) {
    return getLoaderIcon(LOADER_ICON_KEYS[key] ?? key)
}

function loaderIconClass(key: string) {
    return LOADER_ICON_TINTS[key]
}

interface LoaderState {
    loading: boolean
    error: boolean
    versions: LoaderVersionEntry[]
}

const { formatMessage } = useVIntl()
const { handleError } = injectNotificationManager()
const route = useRoute()
const router = useRouter()

const version = computed(() => String(route.query.version ?? ''))

const messages = defineMessages({
    title: {
        id: 'create.instance.loader.title',
        defaultMessage: 'Select a mod loader',
    },
    subtitle: {
        id: 'create.instance.loader.subtitle',
        defaultMessage: 'Optional. Without a loader, a vanilla instance is created.',
    },
    back: {
        id: 'create.instance.version.back',
        defaultMessage: 'Back',
    },
    gameVersionLabel: {
        id: 'create.instance.loader.game-version',
        defaultMessage: 'Game version',
    },
    otherGroup: {
        id: 'create.instance.loader.other',
        defaultMessage: 'Other uncommon loaders',
    },
    loadFailed: {
        id: 'create.instance.loader.load-failed',
        defaultMessage: 'Failed to load loader versions',
    },
    willInstall: {
        id: 'creation-flow.modal.custom-setup.will-install-loader-version',
        defaultMessage: 'Will install: {loader} {version}',
    },
    retry: {
        id: 'create.instance.version.retry',
        defaultMessage: 'Retry',
    },
    unsupported: {
        id: 'create.instance.loader.unsupported',
        defaultMessage: '{loader} does not support game version {version}',
    },
    stable: {
        id: 'create.instance.loader.stable',
        defaultMessage: 'Stable',
    },
    nameLabel: {
        id: 'create.instance.name.label',
        defaultMessage: 'Instance name',
    },
    namePlaceholder: {
        id: 'create.instance.name.placeholder',
        defaultMessage: 'Name your instance',
    },
    download: {
        id: 'create.instance.download',
        defaultMessage: 'Download',
    },
    starting: {
        id: 'create.instance.starting',
        defaultMessage: 'Starting download…',
    },
    noVersion: {
        id: 'create.instance.loader.no-version',
        defaultMessage: 'Pick a game version first',
    },
    noVersionAction: {
        id: 'create.instance.loader.no-version-action',
        defaultMessage: 'Select a game version',
    },
})

const loaderStates = ref<Record<string, LoaderState>>({})
const openSubLoader = ref<string | null>(null)
const selectedLoader = ref<string | null>(null)
const selectedLoaderVersion = ref<string | null>(null)
const instanceName = ref('')
const nameTouched = ref(false)
const downloading = ref(false)
const existingNames = ref<Set<string>>(new Set())

const accordionButtonClass =
    'flex w-full items-center gap-2.5 bg-transparent border-0 p-0 cursor-pointer transition-colors hover:text-[var(--color-text-primary)]'

function getLoaderState(section: LoaderSection): LoaderState {
    let state = loaderStates.value[section.key]
    if (!state) {
        loaderStates.value[section.key] = { loading: false, error: false, versions: [] }
        state = loaderStates.value[section.key]
    }
    return state
}

async function fetchLoaderVersions(section: LoaderSection, force = false) {
    const state = getLoaderState(section)
    if (!force && (state.versions.length > 0 || state.loading)) return
    state.loading = true
    state.error = false
    try {
        const manifest = (await get_loader_versions(section.apiName, version.value)) as {
            gameVersions: Array<{
                id: string
                versionGroup?: string
                loaders: LoaderVersionEntry[]
            }>
            versionGroups?: Array<{ id: string; loaders: LoaderVersionEntry[] }>
        }
        const entry = manifest.gameVersions.find((game) => game.id === version.value)
        state.versions = entry?.versionGroup
            ? (manifest.versionGroups?.find((group) => group.id === entry.versionGroup)?.loaders ??
              [])
            : (entry?.loaders ?? [])
    } catch {
        state.error = true
        state.versions = []
    } finally {
        state.loading = false
    }
}

function toggleSubLoader(section: LoaderSection) {
    if (openSubLoader.value === section.key) {
        openSubLoader.value = null
        return
    }
    openSubLoader.value = section.key
    void fetchLoaderVersions(section)
}

function staggerDelay(index: number, step = 25, cap = 400): number {
    return Math.min(index * step, cap)
}

function selectVersion(section: LoaderSection, loaderVersion: LoaderVersionEntry) {
    if (selectedLoader.value === section.key && selectedLoaderVersion.value === loaderVersion.id) {
        // Re-toggling the active version returns to a vanilla instance.
        selectedLoader.value = null
        selectedLoaderVersion.value = null
        return
    }
    selectedLoader.value = section.key
    selectedLoaderVersion.value = loaderVersion.id
}

const autoInstanceName = computed(() => {
    const base = defaultInstanceName(
        selectedLoader.value,
        version.value,
        selectedLoaderVersion.value,
    )
    if (!base || existingNames.value.size === 0) return base
    if (!existingNames.value.has(base)) return base
    let counter = 1
    while (existingNames.value.has(`${base} (${counter})`)) counter++
    return `${base} (${counter})`
})

watch(
    [selectedLoader, selectedLoaderVersion],
    () => {
        if (!nameTouched.value) instanceName.value = autoInstanceName.value
    },
    { immediate: true },
)

watch(version, () => {
    loaderStates.value = {}
    openSubLoader.value = null
    selectedLoader.value = null
    selectedLoaderVersion.value = null
    nameTouched.value = false
})

async function handleDownload() {
    if (!version.value || downloading.value) return
    downloading.value = true
    try {
        const request: InstallCreateInstanceRequest = {
            name: instanceName.value.trim() || autoInstanceName.value,
            gameVersion: version.value,
            loader: (selectedLoader.value ?? 'vanilla') as InstallCreateInstanceRequest['loader'],
            loaderVersion: selectedLoaderVersion.value,
            adjuncts: [],
            iconPath: null,
            gameDirOverride: null,
        }
        const job = await install_create_instance(request)
        trackEvent('InstanceCreate', { source: 'CreateCustomPage' })
        await router.push({ path: '/downloads', query: { job: job.job_id, tab: 'active' } })
    } catch (error) {
        handleError(error as Error)
    } finally {
        downloading.value = false
    }
}

onMounted(async () => {
    if (!version.value) {
        await router.replace('/create/version')
        return
    }
    try {
        const instances = await list()
        existingNames.value = new Set(instances?.map((instance) => instance.name) ?? [])
    } catch {
        // Name uniqueness is a convenience; downloads still work without it.
    }
})
</script>

<template>
    <div class="box-border flex min-h-full w-full flex-col gap-4 p-6">
        <header class="create-page-appear flex items-start gap-3">
            <Button type="quiet" @click="router.push('/create/version')">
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
            <button
                v-if="version"
                type="button"
                class="ml-auto flex shrink-0 cursor-pointer items-center gap-2 rounded-lg border border-solid border-surface-4 bg-surface-2 p-0 pr-2.5 text-left transition-colors hover:bg-surface-3"
                @click="router.push('/create/version')"
            >
                <span class="py-2 pl-2.5 text-sm text-[var(--color-text-tertiary)]">
                    {{ formatMessage(messages.gameVersionLabel) }}
                </span>
                <span class="py-2 pr-1 font-semibold text-[var(--color-text-primary)]">
                    {{ version }}
                </span>
                <LeftArrowIcon
                    class="size-4 -rotate-90 text-[var(--color-text-tertiary)]"
                    stroke-width="2"
                />
            </button>
        </header>

        <main class="flex flex-1 flex-col gap-3">
            <Admonition
                v-if="!version"
                type="info"
                :header="formatMessage(messages.noVersion)"
                :show-actions-underneath="true"
            >
                <Button type="base" color="brand" @click="router.push('/create/version')">
                    {{ formatMessage(messages.noVersionAction) }}
                </Button>
            </Admonition>

            <div v-else :key="version" class="create-page-appear flex flex-col gap-3">
                <Accordion
                    v-for="(section, groupIdx) in MAIN_LOADERS"
                    :key="section.key"
                    class="create-page-stagger"
                    :style="{ animationDelay: `${groupIdx * 50}ms` }"
                    :button-class="accordionButtonClass"
                    :content-class="'pt-2'"
                    @on-open="fetchLoaderVersions(section)"
                >
                    <template #title>
                        <component
                            :is="loaderIcon(section.key)"
                            class="size-6 shrink-0"
                            :class="loaderIconClass(section.key)"
                        />
                        <span class="text-lg font-semibold text-[var(--color-text-primary)]">
                            {{ formatLoaderLabel(section.key) }}
                        </span>
                        <span
                            v-if="selectedLoader === section.key && selectedLoaderVersion"
                            class="text-base text-[var(--color-text-tertiary)]"
                        >
                            · {{ selectedLoaderVersion }}
                        </span>
                    </template>
                    <div
                        class="flex flex-col gap-0.5 rounded-xl border border-solid border-surface-4 bg-surface-2 p-2"
                    >
                        <LoadingIndicator
                            v-if="loaderStates[section.key]?.loading"
                            class="my-4 flex items-center justify-center"
                        />
                        <template v-else-if="loaderStates[section.key]?.error">
                            <p class="m-0 px-4 py-1.5 text-base text-[var(--color-text-tertiary)]">
                                {{ formatMessage(messages.loadFailed) }}
                            </p>
                            <Button
                                type="quiet"
                                class="self-start"
                                @click="fetchLoaderVersions(section, true)"
                            >
                                {{ formatMessage(messages.retry) }}
                            </Button>
                        </template>
                        <p
                            v-else-if="(loaderStates[section.key]?.versions.length ?? 0) === 0"
                            class="m-0 px-4 py-1.5 text-base text-[var(--color-text-tertiary)]"
                        >
                            {{
                                formatMessage(messages.unsupported, {
                                    loader: formatLoaderLabel(section.key),
                                    version,
                                })
                            }}
                        </p>
                        <button
                            v-for="(entry, rowIdx) in loaderStates[section.key]?.versions ?? []"
                            :key="entry.id"
                            type="button"
                            class="create-page-stagger flex w-full cursor-pointer items-center gap-3 rounded-lg border-0 bg-transparent px-4 py-3 text-left transition-colors hover:bg-surface-3"
                            :style="{ animationDelay: `${staggerDelay(rowIdx)}ms` }"
                            :class="{
                                'bg-surface-3':
                                    selectedLoader === section.key &&
                                    selectedLoaderVersion === entry.id,
                            }"
                            @click="selectVersion(section, entry)"
                        >
                            <component
                                :is="loaderIcon(section.key)"
                                class="size-6 shrink-0 text-[var(--color-text-default)]"
                            />
                            <span class="text-base font-medium text-[var(--color-text-default)]">
                                {{ entry.id }}
                            </span>
                            <Badge
                                v-if="entry.stable"
                                color="green"
                                :type="formatMessage(messages.stable)"
                            />
                            <CheckIcon
                                v-if="
                                    selectedLoader === section.key &&
                                    selectedLoaderVersion === entry.id
                                "
                                class="ml-auto size-5 shrink-0 text-brand"
                                stroke-width="2.5"
                            />
                        </button>
                    </div>
                </Accordion>

                <Accordion
                    class="create-page-stagger"
                    style="animation-delay: 250ms"
                    :button-class="accordionButtonClass"
                    :content-class="'pt-2'"
                >
                    <template #title>
                        <span class="text-lg font-semibold text-[var(--color-text-primary)]">
                            {{ formatMessage(messages.otherGroup) }}
                        </span>
                    </template>
                    <div
                        class="flex flex-col gap-0.5 rounded-xl border border-solid border-surface-4 bg-surface-2 p-2"
                    >
                        <div
                            v-for="(section, subIdx) in OTHER_LOADERS"
                            :key="section.key"
                            class="create-page-stagger"
                            :style="{ animationDelay: `${subIdx * 40}ms` }"
                        >
                            <button
                                type="button"
                                class="flex w-full cursor-pointer items-center gap-3 rounded-lg border-0 bg-transparent px-4 py-3 text-left transition-colors hover:bg-surface-3"
                                :class="{
                                    'bg-surface-3': selectedLoader === section.key,
                                }"
                                @click="toggleSubLoader(section)"
                            >
                                <CheckIcon
                                    v-if="selectedLoader === section.key"
                                    class="size-5 shrink-0 text-brand"
                                    stroke-width="2.5"
                                />
                                <span v-else class="size-5 shrink-0" />
                                <component
                                    :is="loaderIcon(section.key)"
                                    class="size-6 shrink-0"
                                    :class="loaderIconClass(section.key)"
                                />
                                <span
                                    class="text-base font-medium text-[var(--color-text-default)]"
                                >
                                    {{ formatLoaderLabel(section.key) }}
                                </span>
                                <span
                                    v-if="selectedLoader === section.key && selectedLoaderVersion"
                                    class="text-sm text-[var(--color-text-tertiary)]"
                                >
                                    · {{ selectedLoaderVersion }}
                                </span>
                                <LeftArrowIcon
                                    v-if="openSubLoader === section.key"
                                    class="ml-auto size-5 rotate-90 text-[var(--color-text-tertiary)]"
                                    stroke-width="2"
                                />
                                <LeftArrowIcon
                                    v-else
                                    class="ml-auto size-5 -rotate-90 text-[var(--color-text-tertiary)]"
                                    stroke-width="2"
                                />
                            </button>
                            <div
                                v-if="openSubLoader === section.key"
                                class="flex flex-col gap-0.5 py-0.5 pl-12"
                            >
                                <LoadingIndicator
                                    v-if="loaderStates[section.key]?.loading"
                                    class="my-2 flex items-center justify-center"
                                />
                                <template v-else-if="loaderStates[section.key]?.error">
                                    <p
                                        class="m-0 px-4 py-1.5 text-base text-[var(--color-text-tertiary)]"
                                    >
                                        {{ formatMessage(messages.loadFailed) }}
                                    </p>
                                    <Button
                                        type="quiet"
                                        class="self-start"
                                        @click="fetchLoaderVersions(section, true)"
                                    >
                                        {{ formatMessage(messages.retry) }}
                                    </Button>
                                </template>
                                <p
                                    v-else-if="
                                        (loaderStates[section.key]?.versions.length ?? 0) === 0
                                    "
                                    class="m-0 px-4 py-1.5 text-base text-[var(--color-text-tertiary)]"
                                >
                                    {{
                                        formatMessage(messages.unsupported, {
                                            loader: formatLoaderLabel(section.key),
                                            version,
                                        })
                                    }}
                                </p>
                                <button
                                    v-for="(entry, rowIdx) in loaderStates[section.key]?.versions ??
                                    []"
                                    :key="entry.id"
                                    type="button"
                                    class="create-page-stagger flex w-full cursor-pointer items-center gap-3 rounded-lg border-0 bg-transparent px-4 py-3 text-left transition-colors hover:bg-surface-3"
                                    :style="{ animationDelay: `${staggerDelay(rowIdx)}ms` }"
                                    :class="{
                                        'bg-surface-3':
                                            selectedLoader === section.key &&
                                            selectedLoaderVersion === entry.id,
                                    }"
                                    @click="selectVersion(section, entry)"
                                >
                                    <component
                                        :is="loaderIcon(section.key)"
                                        class="size-6 shrink-0 text-[var(--color-text-default)]"
                                    />
                                    <span
                                        class="text-base font-medium text-[var(--color-text-default)]"
                                    >
                                        {{ entry.id }}
                                    </span>
                                    <Badge
                                        v-if="entry.stable"
                                        color="green"
                                        :type="formatMessage(messages.stable)"
                                    />
                                    <CheckIcon
                                        v-if="
                                            selectedLoader === section.key &&
                                            selectedLoaderVersion === entry.id
                                        "
                                        class="ml-auto size-5 shrink-0 text-brand"
                                        stroke-width="2.5"
                                    />
                                </button>
                            </div>
                        </div>
                    </div>
                </Accordion>
            </div>
        </main>

        <footer
            class="create-page-appear sticky bottom-0 z-10 flex flex-col gap-3 rounded-2xl border border-solid border-surface-4 bg-surface-2 p-5 shadow-[0_-8px_24px_-12px_rgba(0,0,0,0.35)]"
            style="animation-delay: 200ms"
        >
            <div class="flex flex-col gap-1.5">
                <span class="text-base font-semibold text-[var(--color-text-primary)]">
                    {{ formatMessage(messages.nameLabel) }}
                </span>
                <StyledInput
                    v-model="instanceName"
                    variant="outlined"
                    :placeholder="formatMessage(messages.namePlaceholder)"
                    @update:model-value="nameTouched = true"
                />
            </div>
            <div class="flex items-center justify-between gap-3">
                <p
                    v-if="version && selectedLoader === null"
                    class="m-0 text-sm text-[var(--color-text-tertiary)]"
                >
                    {{ formatMessage(messages.subtitle) }}
                </p>
                <p
                    v-else-if="version && selectedLoader"
                    class="m-0 text-sm text-[var(--color-text-tertiary)]"
                >
                    {{
                        formatMessage(messages.willInstall, {
                            loader: formatLoaderLabel(selectedLoader),
                            version: selectedLoaderVersion ?? '',
                        })
                    }}
                </p>
                <Button
                    type="colored"
                    color="brand"
                    :disabled="!version || downloading"
                    :loading="downloading"
                    class="min-w-28"
                    @click="handleDownload"
                >
                    <DownloadIcon class="size-4" stroke-width="2" />
                    {{
                        downloading
                            ? formatMessage(messages.starting)
                            : formatMessage(messages.download)
                    }}
                </Button>
            </div>
        </footer>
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
