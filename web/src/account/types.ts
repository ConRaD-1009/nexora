export type User = { id: number; name: string; role: 'admin' | 'member'; mfa: boolean }
export type Member = Pick<User, 'id' | 'name' | 'role'> & { active: boolean; has_password: boolean }
export type Session = { id: string; current: boolean; expires_at: number }

export const errorText = (error: unknown) => error instanceof Error ? error.message : '操作失败，请重试。'

export function newPasswordError(password: string) {
  const size = new TextEncoder().encode(password).length
  return size < 12 || size > 256 ? '密码需为 12 到 256 字节。' : ''
}
