/** 定义文件条目、容量与目录响应，并提供目录请求和文件大小格式化。 */

import { api } from '../api'

export type Entry = { id: string; parent: string | null; name: string; directory: boolean; bytes: number; published: boolean }
export type Capacity = { used:number; pending:number; quota:number; limit:number }
export type Listing = Capacity & { entries:Entry[]; folders:Entry[]; public_enabled:boolean }
export const listFiles = (parent: string | null) => api<Listing>('files' + (parent ? '?parent=' + encodeURIComponent(parent) : ''))
export const newFolder = (name: string, parent: string | null) => api<{id:string}>('files', 'POST', { name, parent })
export const displaySize = (bytes: number) => {
  for (const [size, unit] of [[1048576, 'MiB'], [1024, 'KiB']] as const) {
    if (bytes >= size) return (bytes / size).toLocaleString('zh-CN', { maximumFractionDigits:2 }) + ' ' + unit
  }
  return bytes.toLocaleString('zh-CN') + ' 字节'
}
