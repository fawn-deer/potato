import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// 后端用 rust-embed 打包 web/dist；资源走相对路径，兼容管理端根路径与 H5 的 /e/{ULID}。
export default defineConfig({
  base: './',
  plugins: [react()],
  build: {
    outDir: 'dist',
    emptyOutDir: true,
  },
  server: {
    proxy: {
      '/api': 'http://127.0.0.1:8080',
    },
  },
});
