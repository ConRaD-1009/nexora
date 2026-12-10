import { spawnSync } from 'node:child_process'
import { copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, realpathSync, rmSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = realpathSync(fileURLToPath(new URL('..', import.meta.url)))
const expectedNode = readFileSync(join(root, '.node-version'), 'utf8').trim()
if (process.versions.node !== expectedNode) {
  throw new Error(`Nexora requires Node.js ${expectedNode}. Found ${process.versions.node}.`)
}

const web = join(root, 'web')
const staging = join(root, 'build', 'web')
const stagedSource = join(staging, 'src')
const stagedPublic = join(staging, 'public')
mkdirSync(staging, { recursive: true })
if (relative(staging, realpathSync(staging)) ||
    [stagedSource, stagedPublic].some(path => existsSync(path) && relative(path, realpathSync(path)))) {
  throw new Error('The frontend staging paths must be inside the project build directory.')
}

for (const name of ['package.json', 'package-lock.json', 'index.html', 'tsconfig.json', 'vite.config.ts']) {
  copyFileSync(join(web, name), join(staging, name))
}
rmSync(stagedSource, { recursive: true, force: true })
cpSync(join(web, 'src'), stagedSource, { recursive: true })
rmSync(stagedPublic, { recursive: true, force: true })
cpSync(join(web, 'public'), stagedPublic, { recursive: true })

function npm(args) {
  const options = {
    cwd: staging,
    env: { ...process.env, npm_config_cache: join(root, 'build', 'npm-cache') },
    stdio: 'inherit',
  }
  const result = process.platform === 'win32'
    ? spawnSync('cmd.exe', ['/d', '/c', 'npm.cmd', ...args], options)
    : spawnSync('npm', args, options)
  if (result.error) throw result.error
  if (result.status !== 0) process.exit(result.status ?? 1)
}

npm(['ci', '--no-audit', '--no-fund'])
npm(['run', 'typecheck'])
npm(['run', 'build'])
