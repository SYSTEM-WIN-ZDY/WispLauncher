<script setup lang="ts">
import * as THREE from 'three'
import { onMounted, onUnmounted, ref } from 'vue'

import allayTextureUrl from '@/assets/allay-texture.png'

/**
 * Compact, self-contained 3D Allay avatar, sized down from the About
 * scene's model data for the home AI panel. No pointer interaction, just a
 * gentle idle wing-flap so the avatar reads as alive.
 */

const TEX_SIZE = 32

interface CubeDef {
    x: number
    y: number
    z: number
    w: number
    h: number
    d: number
    inflate: number
    du: number
    dv: number
}

interface PartDef {
    name: string
    parent: 'root' | 'body'
    offset: [number, number, number]
    cubes: CubeDef[]
}

const PARTS: PartDef[] = [
    {
        name: 'head',
        parent: 'root',
        offset: [0, -3.99, 0],
        cubes: [{ x: -2.5, y: -5, z: -2.5, w: 5, h: 5, d: 5, inflate: 0, du: 0, dv: 0 }],
    },
    {
        name: 'body',
        parent: 'root',
        offset: [0, -4, 0],
        cubes: [
            { x: -1.5, y: 0, z: -1, w: 3, h: 4, d: 2, inflate: 0, du: 0, dv: 10 },
            { x: -1.5, y: 0, z: -1, w: 3, h: 5, d: 2, inflate: -0.2, du: 0, dv: 16 },
        ],
    },
    {
        name: 'right_arm',
        parent: 'body',
        offset: [-1.75, 0.5, 0],
        cubes: [{ x: -0.75, y: -0.5, z: -1, w: 1, h: 4, d: 2, inflate: -0.01, du: 23, dv: 0 }],
    },
    {
        name: 'left_arm',
        parent: 'body',
        offset: [1.75, 0.5, 0],
        cubes: [{ x: -0.25, y: -0.5, z: -1, w: 1, h: 4, d: 2, inflate: -0.01, du: 23, dv: 6 }],
    },
    {
        name: 'right_wing',
        parent: 'body',
        offset: [-0.5, 0, 0.6],
        cubes: [{ x: 0, y: 1, z: 0, w: 0, h: 5, d: 8, inflate: 0, du: 16, dv: 14 }],
    },
    {
        name: 'left_wing',
        parent: 'body',
        offset: [0.5, 0, 0.6],
        cubes: [{ x: 0, y: 1, z: 0, w: 0, h: 5, d: 8, inflate: 0, du: 16, dv: 14 }],
    },
]

function buildCubeGeo(cube: CubeDef): THREE.BufferGeometry {
    const { du, dv, x, y, z, w, h, d, inflate } = cube
    const texW = TEX_SIZE
    const texH = TEX_SIZE
    const ex = inflate
    const minX = x - ex
    const maxX = x + w + ex
    const minY = y - ex
    const maxY = y + h + ex
    const minZ = z - ex
    const maxZ = z + d + ex
    const V = [
        [minX, minY, minZ],
        [maxX, minY, minZ],
        [maxX, maxY, minZ],
        [minX, maxY, minZ],
        [minX, minY, maxZ],
        [maxX, minY, maxZ],
        [maxX, maxY, maxZ],
        [minX, maxY, maxZ],
    ] as const

    const U1 = du
    const U2 = du + d
    const U3 = du + d + w
    const U4 = du + d + 2 * w
    const U5 = du + 2 * d + w
    const U6 = du + 2 * d + 2 * w
    const V1 = dv
    const V2 = dv + d
    const V3 = dv + d + h

    interface FaceDef {
        n: [number, number, number]
        idx: [number, number, number, number]
        uv: [number, number][]
    }

    const faces: FaceDef[] = [
        { n: [0, -1, 0], idx: [5, 4, 0, 1], uv: [[U3, V1], [U2, V1], [U2, V2], [U3, V2]] },
        { n: [0, 1, 0], idx: [2, 3, 7, 6], uv: [[U4, V2], [U3, V2], [U3, V1], [U4, V1]] },
        { n: [-1, 0, 0], idx: [0, 4, 7, 3], uv: [[U2, V2], [U1, V2], [U1, V3], [U2, V3]] },
        { n: [0, 0, -1], idx: [1, 0, 3, 2], uv: [[U3, V2], [U2, V2], [U2, V3], [U3, V3]] },
        { n: [1, 0, 0], idx: [5, 1, 2, 6], uv: [[U5, V2], [U3, V2], [U3, V3], [U5, V3]] },
        { n: [0, 0, 1], idx: [4, 5, 6, 7], uv: [[U6, V2], [U5, V2], [U5, V3], [U6, V3]] },
    ]

    const positions: number[] = []
    const normals: number[] = []
    const uvs: number[] = []
    for (const face of faces) {
        for (let k = 0; k < 4; k++) {
            const vi = face.idx[k]
            positions.push(V[vi][0], V[vi][1], V[vi][2])
            normals.push(face.n[0], face.n[1], face.n[2])
            const [u, v] = face.uv[k]
            uvs.push(u / texW, 1 - v / texH)
        }
    }

    const indices: number[] = []
    for (let f = 0; f < faces.length; f++) {
        const base = f * 4
        indices.push(base, base + 1, base + 2, base, base + 2, base + 3)
    }

    const geo = new THREE.BufferGeometry()
    geo.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3))
    geo.setAttribute('normal', new THREE.Float32BufferAttribute(normals, 3))
    geo.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2))
    geo.setIndex(indices)
    return geo
}

function buildBoxMesh(tex: THREE.Texture, cube: CubeDef): THREE.Mesh {
    const mat = new THREE.MeshLambertMaterial({
        map: tex,
        alphaTest: 0.05,
        side: THREE.DoubleSide,
    })
    return new THREE.Mesh(buildCubeGeo(cube), mat)
}

function buildModel(tex: THREE.Texture): THREE.Group {
    const model = new THREE.Group()
    const flip = new THREE.Group()
    flip.scale.set(1, -1, 1)
    model.add(flip)
    const pose = new THREE.Group()
    pose.rotation.y = Math.PI
    flip.add(pose)

    const boneGroups = new Map<string, THREE.Group>()
    for (const part of PARTS) {
        const [bx, by, bz] = part.offset
        const bone = new THREE.Group()
        bone.position.set(bx, by, bz)
        for (const cube of part.cubes) bone.add(buildBoxMesh(tex, cube))
        boneGroups.set(part.name, bone)
        const parentName = part.parent === 'root' ? null : part.parent
        const parent = parentName ? boneGroups.get(parentName) : pose
        parent?.add(bone)
        if (part.name === 'right_wing') wingRight = bone
        else if (part.name === 'left_wing') wingLeft = bone
    }
    model.position.y = 3
    model.scale.setScalar(0.9)
    return model
}

const canvasRef = ref<HTMLCanvasElement>()
let renderer: THREE.WebGLRenderer | null = null
let scene: THREE.Scene | null = null
let camera: THREE.OrthographicCamera | null = null
let wingRight: THREE.Group | null = null
let wingLeft: THREE.Group | null = null
let flapPhase = 0
let frame: number | null = null
let lastTime = 0

function tick(now: number) {
    frame = requestAnimationFrame(tick)
    if (!renderer || !scene || !camera) return
    const delta = Math.min(now - lastTime, 100)
    lastTime = now
    if (wingRight && wingLeft) {
        flapPhase += delta * 0.003
        const flap = Math.sin(flapPhase) * 0.5
        wingRight.rotation.x = -0.6 + flap
        wingLeft.rotation.x = 0.6 - flap
    }
    renderer.render(scene, camera)
}

onMounted(() => {
    const canvas = canvasRef.value
    if (!canvas) return

    const texture = new THREE.TextureLoader().load(allayTextureUrl, (tex) => {
        tex.magFilter = THREE.NearestFilter
        tex.minFilter = THREE.NearestFilter
    })

    renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: false })
    renderer.setSize(canvas.clientWidth || 128, canvas.clientHeight || 128, false)

    scene = new THREE.Scene()
    camera = new THREE.OrthographicCamera(-30, 30, 30, -30, -10, 100)
    camera.position.z = 30
    scene.add(camera)
    scene.add(new THREE.AmbientLight(0xffffff, 1.7))
    const sun = new THREE.DirectionalLight(0xffffff, 1.3)
    sun.position.set(2, 5, 8)
    scene.add(sun)

    scene.add(buildModel(texture))

    lastTime = performance.now()
    frame = requestAnimationFrame(tick)
})

onUnmounted(() => {
    if (frame !== null) cancelAnimationFrame(frame)
    frame = null
    renderer?.dispose()
    renderer = null
    scene = null
    camera = null
    wingRight = null
    wingLeft = null
})
</script>

<template>
    <canvas ref="canvasRef" class="size-full" />
</template>

<style scoped>
.ai-avatar-scene {
    width: 100%;
    height: 100%;
}
</style>
