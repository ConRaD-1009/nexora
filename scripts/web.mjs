/** 在项目构建目录隔离安装前端依赖、执行类型检查并生成可部署资源。 */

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
// 在清理暂存源码之前，确认构建目录及其子路径没有经符号链接指向别处。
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

// 统一把 npm 缓存保存在项目构建目录，并将子命令失败传递给调用方。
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
