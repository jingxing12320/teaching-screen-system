import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

export default defineConfig(({ mode }) => ({
  plugins: [react()],
  base: mode === 'production' ? '/screen/' : '/',
  server: {
    proxy: {
      // 🌟 核心升级：改用对象配置，并强制使用 127.0.0.1
      '/api': {
        target: 'http://127.0.0.1:3000',
        changeOrigin: true,
      },
      '/uploads': {
        target: 'http://127.0.0.1:3000',
        changeOrigin: true,
      }
    },
    hmr: {
      overlay: true
    },
    // 强制刷新
    force: true
  }
}))