import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// 后端用 rust-embed 打包 web/dist；资源使用根路径，确保 /e/{ULID} 页面也能正确加载 /assets。
export default defineConfig({
  base: '/',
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
