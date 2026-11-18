/**
 * Publish a release and its assets to a Codeberg (Forgejo/Gitea) repository and
 * maintain the Tauri updater `latest.json` used by the updater endpoint in
 * tauri-release.conf.json.
 *
 * Usage:
 *   node scripts/axolotl/codeberg-release.mjs publish <tag> <assets-dir> [--dry-run]
 *
 * The command is idempotent and incremental: it reuses an existing release with
 * the same tag, skips assets that are already attached, and regenerates
 * `latest.json` from the release's current asset list. Multiple platform jobs
 * can therefore publish to the same release; each call refreshes the manifest.
 * Only updater archives with a matching `.sig` are referenced, so a partial
 * (e.g. Linux-only) release still produces a valid manifest.
 *
 * Environment:
 *   CODEBERG_TOKEN        PAT with repo write access (required unless --dry-run)
 *   CODEBERG_REPO         owner/repo (default SYSTEM-WIN-ZDY/Wisp)
 *   CODEBERG_API_ENDPOINT API base (default https://codeberg.org/api/v1)
 */
import fs from 'node:fs'
import path from 'node:path'

const VERSION_PATTERN =
    /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$/

const [command, tag, assetsDirArg, ...rest] = process.argv.slice(2)
const dryRun = rest.includes('--dry-run')

function fail(message) {
    throw new Error(`codeberg-release: ${message}`)
}

function releaseVersion(value) {
    if (typeof value !== 'string' || !VERSION_PATTERN.test(value)) {
        fail(`Expected a version tag like v1.2.3 or v0.0.1-beta1, received ${value}`)
    }
    return value.slice(1)
}

if (command !== 'publish' || !tag || !assetsDirArg) {
    fail('Usage: node codeberg-release.mjs publish <tag> <assets-dir> [--dry-run]')
}
releaseVersion(tag)

const repo = process.env.CODEBERG_REPO || 'SYSTEM-WIN-ZDY/Wisp'
if (!/^[\w.-]+\/[\w.-]+$/.test(repo)) fail(`Invalid CODEBERG_REPO: ${repo}`)
const apiEndpoint = (process.env.CODEBERG_API_ENDPOINT || 'https://codeberg.org/api/v1').replace(
    /\/$/,
    '',
)
const siteBase = apiEndpoint.replace(/\/api\/v1$/, '')
const token = process.env.CODEBERG_TOKEN
if (!token && !dryRun) fail('CODEBERG_TOKEN is required')

const assetsDir = path.resolve(assetsDirArg)
if (!fs.existsSync(assetsDir) || !fs.statSync(assetsDir).isDirectory()) {
    fail(`Assets directory not found: ${assetsDir}`)
}

const prerelease = tag.includes('-')
const localAssets = fs
    .readdirSync(assetsDir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name !== 'latest.json')
    .map((entry) => entry.name)
    .sort()

async function apiFetch(url, options = {}, allowed = []) {
    const response = await fetch(url, {
        ...options,
        headers: {
            Authorization: `token ${token}`,
            Accept: 'application/json',
            ...(options.headers || {}),
        },
    })
    if (!response.ok && !allowed.includes(response.status)) {
        fail(
            `${options.method || 'GET'} ${url} failed (${response.status}): ${await response.text()}`,
        )
    }
    return response
}

async function findRelease() {
    const response = await apiFetch(
        `${apiEndpoint}/repos/${repo}/releases/tags/${encodeURIComponent(tag)}`,
        {},
        [404],
    )
    return response.status === 404 ? null : await response.json()
}

async function createRelease() {
    const body = {
        tag_name: tag,
        name: `WispLauncher ${tag}`,
        body: `WispLauncher ${tag}`,
        prerelease,
        draft: false,
        target_commitish: 'main',
    }
    const response = await apiFetch(`${apiEndpoint}/repos/${repo}/releases`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
    })
    return await response.json()
}

async function uploadAsset(releaseId, filename, bytes) {
    const response = await apiFetch(
        `${apiEndpoint}/repos/${repo}/releases/${releaseId}/assets?name=${encodeURIComponent(filename)}`,
        {
            method: 'POST',
            headers: { 'Content-Type': 'application/octet-stream' },
            body: bytes,
        },
        [409],
    )
    return response.status === 409 ? null : await response.json()
}

// Tauri updater v1 target suffixes -> platform keys (mirrors create-update-manifest.mjs).
const UPDATER_TARGETS = [
    { suffix: '_universal.app.tar.gz', platforms: ['darwin-aarch64', 'darwin-x86_64'] },
    { suffix: '_aarch64.AppImage.tar.gz', platforms: ['linux-aarch64'] },
    { suffix: '_amd64.AppImage.tar.gz', platforms: ['linux-x86_64'] },
    { suffix: '_x64-setup.nsis.zip', platforms: ['windows-x86_64'] },
]

function downloadUrl(filename) {
    return `${siteBase}/${repo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(filename)}`
}

/** Build the updater manifest from a set of release asset names + a sig resolver. */
async function buildManifest(assetNames, readSignature) {
    const platforms = {}
    for (const target of UPDATER_TARGETS) {
        const matches = assetNames.filter((name) => name.endsWith(target.suffix))
        if (matches.length !== 1) continue
        const archive = matches[0]
        const sig = await readSignature(archive)
        if (!sig || sig.trim().length < 32) continue
        for (const platform of target.platforms) {
            platforms[platform] = { signature: sig.trim(), url: downloadUrl(archive) }
        }
    }
    return {
        version: releaseVersion(tag),
        notes: `WispLauncher ${tag}`,
        pub_date: new Date().toISOString(),
        platforms,
    }
}

async function main() {
    console.log(`==> Publishing ${tag} (${prerelease ? 'prerelease' : 'release'}) to ${repo}`)
    console.log(`==> Local assets: ${localAssets.join(', ') || '(none)'}`)
    if (dryRun) {
        const manifest = await buildManifest(localAssets, async (archive) => {
            const p = path.join(assetsDir, `${archive}.sig`)
            return fs.existsSync(p) ? fs.readFileSync(p, 'utf8') : null
        })
        console.log('==> Dry run; manifest:')
        console.log(JSON.stringify(manifest, null, 2))
        return
    }

    let release = await findRelease()
    if (release) {
        console.log(`==> Reusing release #${release.id}`)
    } else {
        release = await createRelease()
        console.log(`==> Created release #${release.id}`)
    }

    for (const filename of localAssets) {
        await uploadAsset(release.id, filename, fs.readFileSync(path.join(assetsDir, filename)))
        console.log(`==> Uploaded ${filename}`)
    }

    // Regenerate the manifest from the release's full, current asset list so
    // incremental uploads from other platform jobs are reflected.
    const refreshed = await findRelease()
    const releaseAssets = (refreshed?.assets ?? []).map((asset) => asset.name)
    const sigCache = new Map()
    const manifest = await buildManifest(releaseAssets, async (archive) => {
        if (sigCache.has(archive)) return sigCache.get(archive)
        // Prefer the freshly built local signature when available.
        const local = path.join(assetsDir, `${archive}.sig`)
        let sig = fs.existsSync(local) ? fs.readFileSync(local, 'utf8') : null
        if (!sig) {
            // Otherwise download the signature attached to the release.
            const response = await fetch(downloadUrl(`${archive}.sig`))
            sig = response.ok ? await response.text() : null
        }
        sigCache.set(archive, sig)
        return sig
    })

    const manifestPath = path.join(assetsDir, 'latest.json')
    fs.writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`)
    await uploadAsset(release.id, 'latest.json', fs.readFileSync(manifestPath))
    console.log(
        `==> Refreshed latest.json (${Object.keys(manifest.platforms).length} updater platforms)`,
    )
    console.log(`==> Release: ${siteBase}/${repo}/releases/tag/${encodeURIComponent(tag)}`)
}

main().catch((error) => {
    console.error(error.message)
    process.exit(1)
})
