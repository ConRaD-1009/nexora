/** 按模态实例维护滚动锁，多个浮层并存时避免提前解锁页面。 */

const locks = new Set<HTMLDialogElement>()

/** 用模态实例标记持锁者，最后一个模态释放时才恢复页面滚动。 */
export function setDialogScrollLock(dialog: HTMLDialogElement, locked: boolean) {
  if (locked) locks.add(dialog)
  else locks.delete(dialog)
  document.documentElement.classList.toggle('dialog-scroll-lock', locks.size > 0)
}
