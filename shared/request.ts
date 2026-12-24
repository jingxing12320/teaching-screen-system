// All application fetch calls use this transport. Only safe GETs are retried.
const pending = new Map<string, Promise<Response>>()
export async function apiFetch(input: string, init: RequestInit = {}): Promise<Response> {
  const base = import.meta.env.VITE_API_BASE || '/api'
  const url = input.startsWith('/api/') ? `${base}${input.slice(4)}` : input
  const read = !init.method || init.method.toUpperCase() === 'GET'
  const dedup = read && !init.signal
  if (dedup && pending.has(url)) return (await pending.get(url)!).clone()
  const execute = async () => {
    for (let attempt = 0; ; attempt++) {
      const controller = new AbortController()
      const abort = () => controller.abort(init.signal?.reason)
      init.signal?.addEventListener('abort', abort, { once: true })
      if (init.signal?.aborted) abort()
      const timeout = setTimeout(() => controller.abort(), 15000)
      try {
        const response = await globalThis.fetch(url, { ...init, credentials: 'include', signal: controller.signal })
        if (response.status === 401 && !url.endsWith('/login') && !url.endsWith('/me')) window.dispatchEvent(new Event('session-expired'))
        if (!read || response.status < 500 || attempt >= 2) return response
      } catch (error) {
        if (!read || attempt >= 2 || init.signal?.aborted) throw error
      } finally {
        clearTimeout(timeout)
        init.signal?.removeEventListener('abort', abort)
      }
      await new Promise(resolve => setTimeout(resolve, 500 * 2 ** attempt))
    }
  }
  const request = execute()
  if (dedup) pending.set(url, request)
  try { return (await request).clone() } finally { if (dedup) pending.delete(url) }
}
