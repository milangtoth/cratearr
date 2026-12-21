import react from '@vitejs/plugin-react';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import svgr from 'vite-plugin-svgr';

const src = (path: string) =>
  fileURLToPath(new URL(`./src/${path}`, import.meta.url));
const backend = process.env.CRATEARR_BACKEND ?? 'http://localhost:5055';

export default defineConfig({
  plugins: [
    react(),
    // Seerr imports every .svg as a React component
    svgr({ include: '**/*.svg', svgrOptions: { exportType: 'default' } }),
  ],
  resolve: {
    alias: [
      { find: /^@app\//, replacement: src('') },
      { find: /^@server\//, replacement: src('server-types/') },
      { find: /^next\//, replacement: src('compat/next/') },
    ],
  },
  define: {
    // Must match CRATEARR_COMMIT in the server build: StatusChecker compares them
    'process.env.commitTag': JSON.stringify(process.env.COMMIT_TAG ?? 'local'),
  },
  server: {
    port: 5173,
    proxy: Object.fromEntries(
      ['/api', '/imageproxy', '/avatarproxy'].map((path) => [path, backend])
    ),
  },
});
