# sdkwork-stocks-pc

PC surface root for `sdkwork-stocks`.

- Architecture: `APP_PC_ARCHITECTURE_SPEC.md`
- UI standard: `APP_PC_REACT_UI_SPEC.md`
- Dev port: `4173`
- Package: `sdkwork-stocks-pc`

## Structure

```text
apps/sdkwork-stocks-pc/
  index.html
  package.json
  specs/
    component.spec.json
  src/
    App.tsx
    main.tsx
    pages/
      MarketPage.tsx
    services/
      stocks.ts
    styles.css
    index.css
    vite-env.d.ts
  tsconfig.json
  vite.config.ts
```

`App.tsx` is the shell; `pages/MarketPage.tsx` owns the market browser UI
(market filter, search, quote table, anonymous local watchlist persisted in
`localStorage`, daily sparkline) and `services/stocks.ts` wraps the generated
`sdkwork-stocks-open-sdk`. The SDK is a
workspace dependency; `build:sdk` runs before `typecheck`/`build` so `dist/`
exports exist. Base URL comes from
`VITE_SDKWORK_STOCKS_APPLICATION_PUBLIC_HTTP_URL` (fallback
`http://127.0.0.1:18083`). Output follows `dist/{standalone|cloud}/{dev|test|staging|demo|prod}`.

`src/composition/components.ts` is the generated component registry. `src/composition/sdkClients.ts` constructs the selected TypeScript app SDK clients with one shared base URL and token manager. Per-component settings live in `config/components/<id>.json`.

PC uses the persistent left rail. H5 uses a fixed bottom tab bar with `Overview / Surfaces / Components`; the tab panels are switched in place and respect the safe-area inset.

## Commands

```bash
pnpm --dir apps/sdkwork-stocks-pc typecheck
pnpm --dir apps/sdkwork-stocks-pc build
pnpm dev        # from the repository root; starts every selected surface
```

## Build Output

`vite build` writes `dist/<deployment-profile>/<environment>/index.html` plus hashed assets. The default is `dist/standalone/prod`.

## Boundaries

- Do not import another architecture's UI or host implementation.
- Do not build raw HTTP calls or manual auth headers; consume generated SDKs through `src/composition/sdkClients.ts` and service ports.
- Do not add a second SDK inventory outside the generated composition registry.
- Generated SDK output stays under `sdks/`; never hand-edit it.
- Keep `specs/component.spec.json` aligned with public exports, ports, and runtime entrypoints.

See `../../../sdkwork-specs/APP_PC_ARCHITECTURE_SPEC.md` and `../../../sdkwork-specs/APP_PC_REACT_UI_SPEC.md`.
