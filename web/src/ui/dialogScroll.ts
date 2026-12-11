const locks = new Set<HTMLDialogElement>()

export function setDialogScrollLock(dialog: HTMLDialogElement, locked: boolean) {
  if (locked) locks.add(dialog)
  else locks.delete(dialog)
  document.documentElement.classList.toggle('dialog-scroll-lock', locks.size > 0)
}
