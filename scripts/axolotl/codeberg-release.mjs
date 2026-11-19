/**
 * Publish a release and its assets to a Codeberg (Forgejo/Gitea) repository and
 * maintain the Tauri updater `latest.json` used by the updater endpoint in
 * tauri-release.conf.json.
 *
 * Usage:
 *   node scripts/axolotl/codeberg-release.mjs publish <tag> <assets-dir> [--dry-run]
 *
 * HTTP is performed via `curl` (spawned) rather than global fetch: some minimal
 * proot Node builds have a broken undici network stack while curl works fine.
 * The command is idempotent and incremental: it reuses an existing release,
 * skips assets already attached (409), and regenerates latest.json from the
 * release's current asset list so multiple platform jobs can publish safely.
 *
 * Environment:
 *   CODEBERG_TOKEN        PAT with repo write access (required unless --dry-run)
 *   CODEBERG_REPO         owner/repo (default SYSTEM-WIN-ZDY/Wisp)
 *   CODEBERG_API_ENDPOINT API base (default https://codeberg.org/api/v1)
 */
import { spawnSync } from 'node:child_process'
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

/** Run curl and return { status, body }; never throws on HTTP errors. */
function http(method, url, { headers = [], data, dataBinary, attempts = 4 } = {}) {
    const args = ['-sS', '-X', method, '-o', '-', '-w', '\n%{http_code}', '--max-time', '300']
    for (const header of headers) args.push('-H', header)
    args.push('-H', `Authorization: token ${token}`)
    if (dataBinary) args.push('--data-binary', `@${dataBinary}`)
    else if (data !== undefined) args.push('--data', data)
    args.push(url)

    let last
    for (let i = 0; i < attempts; i++) {
        const result = spawnSync('curl', args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 })
        if (result.error) {
            last = result.error.message
        } else {
            const output = result.stdout ?? ''
            const split = output.lastIndexOf('\n')
            const body = split >= 0 ? output.slice(0, split) : output
            const status = Number(split >= 0 ? output.slice(split + 1).trim() : 0)
            if (status >= 200 && status < 300) return { status, body }
            last = `HTTP ${status}: ${body.slice(0, 300)}`
            if (status >= 400 && status < 500) return { status, body }
        }
        if (i < attempts - 1) {
            const delay = 2000 * (i + 1)
            console.log(`==> request failed (${last}); retrying in ${delay}ms`)
            spawnSync('sleep', [String(delay / 1000)])
        }
    }
    fail(`request to ${url} failed after ${attempts} attempts: ${last}`)
}

function asJson({ status, body }) {
    try {
        return JSON.parse(body)
    } catch {
        fail(`Invalid JSON response (status ${status}): ${body.slice(0, 300)}`)
    }
}

function findRelease() {
    const { status, body } = http('GET', `${apiEndpoint}/repos/${repo}/releases/tags/${encodeURIComponent(tag)}`)
    return status === 404 ? null : asJson({ status, body })
}

/**
 * Release body with clear download guidance: which files are installers for
 * users and which are updater-internal files that must not be downloaded.
 */
function renderReleaseBody(assetNames) {
    const installers = assetNames.filter((name) => /\.(exe|deb|rpm|AppImage|dmg|zip)$/.test(name) && !name.endsWith('.nsis.zip'))
    const lines = [
        `WispLauncher ${tag}`,
        '',
        '## 下载 / Downloads',
        '',
        '请只下载对应平台的**安装包**，不要手动下载更新用的文件。',
        'Please download only the **installer** for your platform; do not manually download the update files.',
        '',
    ]
    for (const name of installers) lines.push(`- \`${name}\``)
    lines.push(
        '',
        '> 以下文件仅供自动更新后台使用，**请勿手动下载**：',
        '> The following files are for automatic updates only — **do not download them**:',
        '',
        '> - `*.nsis.zip`（更新归档 / update archive）',
        '> - `*.sig`（更新签名 / update signatures）',
        '> - `latest.json`（更新清单 / update manifest）',
        '',
    )
    return lines.join('\n')
}

function createRelease(body) {
    const payload = JSON.stringify({
        tag_name: tag,
        name: `WispLauncher ${tag}`,
        body,
        prerelease,
        draft: false,
        target_commitish: 'main',
    })
    return asJson(
        http('POST', `${apiEndpoint}/repos/${repo}/releases`, {
            headers: ['Content-Type: application/json'],
            data: payload,
        }),
    )
}

function updateReleaseBody(releaseId, body) {
    http('PATCH', `${apiEndpoint}/repos/${repo}/releases/${releaseId}`, {
        headers: ['Content-Type: application/json'],
        data: JSON.stringify({ body }),
    })
}

function uploadAsset(releaseId, filename) {
    const { status } = http(
        'POST',
        `${apiEndpoint}/repos/${repo}/releases/${releaseId}/assets?name=${encodeURIComponent(filename)}`,
        {
            headers: ['Content-Type: application/octet-stream'],
            dataBinary: path.join(assetsDir, filename),
        },
    )
    return status !== 409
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

function readSignature(archive, assetNames) {
    if (!assetNames.includes(`${archive}.sig`)) return null
    const local = path.join(assetsDir, `${archive}.sig`)
    let sig = fs.existsSync(local) ? fs.readFileSync(local, 'utf8') : null
    if (!sig) {
        const result = spawnSync('curl', ['-sS', '--max-time', '60', downloadUrl(`${archive}.sig`)], {
            encoding: 'utf8',
        })
        sig = result.status === 0 ? result.stdout : null
    }
    return sig
}

function buildManifest(assetNames) {
    const platforms = {}
    for (const target of UPDATER_TARGETS) {
        const matches = assetNames.filter((name) => name.endsWith(target.suffix))
        if (matches.length !== 1) continue
        const archive = matches[0]
        const sig = readSignature(archive, assetNames)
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

function main() {
    console.log(`==> Publishing ${tag} (${prerelease ? 'prerelease' : 'release'}) to ${repo}`)
    console.log(`==> Local assets: ${localAssets.join(', ') || '(none)'}`)
    if (dryRun) {
        console.log('==> Dry run; manifest:')
        console.log(JSON.stringify(buildManifest(localAssets), null, 2))
        return
    }

    let release = findRelease()
    if (release) {
        console.log(`==> Reusing release #${release.id}`)
    } else {
        release = createRelease(renderReleaseBody(localAssets))
        console.log(`==> Created release #${release.id}`)
    }

    // Forgejo accepts duplicate asset names (returns 201), so skip assets that
    // are already attached to avoid duplicates on incremental/retried runs.
    const existing = new Set((release.assets ?? []).map((a) => a.name))
    for (const filename of localAssets) {
        if (existing.has(filename)) {
            console.log(`==> Already present ${filename}`)
            continue
        }
        const uploaded = uploadAsset(release.id, filename)
        existing.add(filename)
        console.log(`==> ${uploaded ? 'Uploaded' : 'Already present'} ${filename}`)
    }

    const refreshed = findRelease()
    const assetNames = (refreshed?.assets ?? []).map((a) => a.name)
    const manifest = buildManifest(assetNames)
    const manifestPath = path.join(assetsDir, 'latest.json')
    fs.writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`)
    // Replace any existing latest.json attachment so it always reflects the
    // newest manifest instead of accumulating duplicates.
    for (const asset of refreshed?.assets ?? []) {
        if (asset.name === 'latest.json') {
            http('DELETE', `${apiEndpoint}/repos/${repo}/releases/${release.id}/assets/${asset.id}`)
        }
    }
    uploadAsset(release.id, 'latest.json')
    // Keep the release body in sync with the actual assets (installer list +
    // "do not download" note for updater-internal files).
    updateReleaseBody(release.id, renderReleaseBody(assetNames))
    console.log(
        `==> Refreshed latest.json (${Object.keys(manifest.platforms).length} updater platforms)`,
    )
    console.log(`==> Release: ${siteBase}/${repo}/releases/tag/${encodeURIComponent(tag)}`)
}

try {
    main()
} catch (error) {
    console.error(error.message)
    process.exit(1)
}
