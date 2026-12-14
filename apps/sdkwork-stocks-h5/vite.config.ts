import { resolveBrowserDistOutDir } from "../../../sdkwork-specs/tools/browser-dist-layout.mjs";
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

const deploymentProfile = process.env.SDKWORK_DEPLOYMENT_PROFILE ?? 'standalone';
const environment = process.env.SDKWORK_ENVIRONMENT ?? 'prod';
const port = Number(process.env.SDKWORK_DEV_PORT ?? '4174');
const ENVIRONMENT_ALIAS: Record<string, string> = { dev: 'development', prod: 'production' };
const runtimeProfileId = `${deploymentProfile}.${ENVIRONMENT_ALIAS[environment] ?? environment}`;

export default defineConfig({
  // React must resolve to one instance: a second copy makes every hook in it read a null dispatcher.
  resolve: { dedupe: ['react', 'react-dom'] },
  base: './',
  plugins: [
    react(),
    {
      // Dev shadow (BROWSER_RUNTIME_ENV_SPEC section 2-3): serve the
      // per-profile etc/browser source for public/runtime-env.json so a
      // deploy-time document cannot poison the dev server.
      name: 'sdkwork-stocks-h5-runtime-env-dev-shadow',
      configureServer(server) {
        server.middlewares.use('/runtime-env.json', (req, res, next) => {
          if (req.method !== 'GET' && req.method !== 'HEAD') {
            next();
            return;
          }
          const source = resolve(import.meta.dirname, 'etc', 'browser', `runtime-env.${runtimeProfileId}.json`);
          try {
            res.setHeader('Content-Type', 'application/json');
            res.end(readFileSync(source, 'utf8'));
          } catch {
            next();
          }
        });
      },
    },
  ],
  define: {
    'import.meta.env.VITE_SDKWORK_DEPLOYMENT_PROFILE': JSON.stringify(deploymentProfile),
    'import.meta.env.VITE_SDKWORK_ENVIRONMENT': JSON.stringify(environment),
  },
  server: {
    host: '127.0.0.1',
    port,
    strictPort: true,
  },
  preview: {
    host: '127.0.0.1',
    port,
    strictPort: true,
  },
  build: {
    outDir: resolveBrowserDistOutDir(environment, deploymentProfile),
    emptyOutDir: true,
    sourcemap: true,
  },
});
