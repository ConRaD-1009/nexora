/** 封装同源 JSON API 与浏览器通行密钥交互，并以 HTTP 状态区分操作失败。 */

export class ApiError extends Error {
  constructor(public status: number, message: string) {
    super(message)
  }
}

/** 普通请求发送 JSON，传入 File 时保留原始文件体。错误包含 HTTP 状态。 */
export async function api<T = unknown>(path: string, method = 'GET', data?: unknown): Promise<T> {
  const raw = data instanceof File
  const response = await fetch('/api/' + path, {
    method, cache: 'no-store',
    headers: data === undefined || raw ? undefined : { 'Content-Type': 'application/json' },
    body: data === undefined ? undefined : raw ? data : JSON.stringify(data),
  }).catch(() => {
    throw new Error(method === 'GET'
      ? '无法连接 Nexora，请检查网络后重试。'
      : '连接中断，无法确认操作结果。请在恢复连接后核对当前状态。')
  })
  if (!response.ok) {
    const detail = await response.json().catch(() => ({}))
    throw new ApiError(response.status, detail.error || `请求失败（${response.status}）`)
  }
  return response.json() as Promise<T>
}

interface Ceremony {
  id: string
  options: { publicKey: Record<string, unknown> }
}

export const supportsPasskeys = () => window.isSecureContext
  && typeof window.PublicKeyCredential?.parseRequestOptionsFromJSON === 'function'
  && typeof window.PublicKeyCredential?.parseCreationOptionsFromJSON === 'function'
  && typeof navigator.credentials?.get === 'function'

// 先向服务端领取挑战，再交由浏览器与凭据提供方交互，最后提交验证结果。
async function passkey(path: string, create: boolean, name?: string) {
  if (!supportsPasskeys()) throw new Error('此浏览器或访问地址不支持通行密钥，请使用 HTTPS 或本机地址。')
  const {id, options} = await api<Ceremony>('account/passkeys/' + path, 'POST', name ? { name } : undefined)
  const credential = create
    ? await navigator.credentials.create({publicKey: PublicKeyCredential.parseCreationOptionsFromJSON(options.publicKey as unknown as PublicKeyCredentialCreationOptionsJSON)})
    : await navigator.credentials.get({publicKey: PublicKeyCredential.parseRequestOptionsFromJSON(options.publicKey as unknown as PublicKeyCredentialRequestOptionsJSON)})
  if (!(credential instanceof PublicKeyCredential)) throw new Error('未取得通行密钥')
  await api('account/passkeys/' + path, 'PUT', {id, credential: credential.toJSON()})
}

export const registerPasskey = () => passkey('register', true)
export const loginPasskey = (name: string) => passkey('login', false, name)
