# sdkwork-stocks-h5

H5 surface root for `sdkwork-stocks`.

- Architecture: `APP_H5_ARCHITECTURE_SPEC.md`
- UI standard: `APP_MOBILE_REACT_UI_SPEC.md`
- Dev port: `4174`
- Package: `sdkwork-stocks-h5`

## Structure

```text
apps/sdkwork-stocks-h5/
  index.html
  package.json
  specs/
    component.spec.json
  src/
    App.tsx
    main.tsx
    pages/MarketPage.tsx
    services/stocks.ts
    styles.css
    index.css
    vite-env.d.ts
  tsconfig.json
  vite.config.ts
```

The H5 market browser reuses the PC page/service and generated
`sdkwork-stocks-open-sdk`; the responsive layout collapses to a single column and
keeps the same market filter, search, quote table, anonymous local watchlist
(localStorage) and daily sparkline. Build and
typecheck first build the linked SDK workspace package. Base URL comes from
`VITE_SDKWORK_STOCKS_APPLICATION_PUBLIC_HTTP_URL`.

`src/` is the shell composition boundary. Add business pages, services, state, and workflow components under `packages/` when the first workflow is implemented. Do not grow business behavior in `App.tsx`.

`src/composition/components.ts` is the generated component registry. `src/composition/sdkClients.ts` constructs the selected TypeScript app SDK clients with one shared base URL and token manager. Per-component settings live in `config/components/<id>.json`.

PC uses the persistent left rail. H5 uses a fixed bottom tab bar with `Overview / Surfaces / Components`; the tab panels are switched in place and respect the safe-area inset.

## Commands

```bash
pnpm --dir apps/sdkwork-stocks-h5 typecheck
pnpm --dir apps/sdkwork-stocks-h5 build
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

See `../../../sdkwork-specs/APP_H5_ARCHITECTURE_SPEC.md` and `../../../sdkwork-specs/APP_MOBILE_REACT_UI_SPEC.md`.
