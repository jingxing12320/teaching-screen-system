// 功能：创建 Axios 实例并根据环境选择 API_BASE。
import axios, { AxiosResponse } from 'axios'

// 优先级：Electron 注入 > VITE_API_BASE > 默认开发/生产地址。
const injected = (globalThis as any)?.electron?.API_BASE
export const API_BASE = injected ?? (import.meta.env.VITE_API_BASE ?? '/api')

export const http = axios.create({
  baseURL: API_BASE,
  withCredentials: true,
  timeout: 15000,
})

http.interceptors.response.use(
  (resp: AxiosResponse) => resp,
  (err: any) => { if (err.response?.status === 401 && !err.config?.url?.endsWith('/login') && !err.config?.url?.endsWith('/me')) window.dispatchEvent(new Event('session-expired')); return Promise.reject(err) }
)
