/** 描述账户接口返回的数据，并集中维护密码输入约束和界面错误文案。 */

export type User = { id: number; name: string; role: 'admin' | 'member'; mfa: boolean }
export type Member = Pick<User, 'id' | 'name' | 'role'> & { active: boolean; has_password: boolean }
export type Session = { id: string; current: boolean; expires_at: number }

export const errorText = (error: unknown) => error instanceof Error ? error.message : '操作失败，请重试。'

/** 以 UTF-8 字节数核对密码长度，与服务端的字节上限一致。 */
export function newPasswordError(password: string) {
  const size = new TextEncoder().encode(password).length
  return size < 12 || size > 256 ? '密码需为 12 到 256 字节。' : ''
}
