import { fileURLToPath, URL } from 'node:url'
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

// 本地 Node 服务（server.mjs）的地址：开发时由 Vite 代理 /api 与 /shots 过去
const API_TARGET = 'http://127.0.0.1:8765'

const proxy = {
  '/api': { target: API_TARGET, changeOrigin: false },
  '/shots': { target: API_TARGET, changeOrigin: false },
}

export default defineConfig({
  plugins: [vue()],
  // 迁移期：public/ 还是旧版界面（由 Node 服务提供），别让 Vite 把它拷进 dist
  publicDir: false,
  resolve: {
    alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) },
  },
  server: { port: 5173, strictPort: true, proxy },
  preview: { port: 5173, strictPort: true, proxy },
  build: { outDir: 'dist', emptyOutDir: true },
})
