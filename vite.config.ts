import { fileURLToPath, URL } from 'node:url'
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

export default defineConfig({
  plugins: [vue()],
  resolve: {
    alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) },
  },
  server: {
    // 固定 IPv4，Tauri 的 devUrl 也用它，避免 localhost 解析到 ::1 导致白屏
    host: '127.0.0.1',
    port: 5173,
    strictPort: true,
    watch: {
      // 别去监视 Rust 构建产物，否则会 EBUSY
      ignored: ['**/src-tauri/**', '**/dist/**', '**/node_modules/**'],
    },
  },
  preview: { host: '127.0.0.1', port: 5173, strictPort: true },
  build: { outDir: 'dist', emptyOutDir: true },
})
