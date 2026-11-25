import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const manifest = JSON.parse(
  readFileSync(new URL("../specs/iam.module.manifest.json", import.meta.url), "utf8"),
);
const routeManifest = readFileSync(
  new URL(
    "../crates/sdkwork-routes-stocks-app-api/src/http_route_manifest.rs",
    import.meta.url,
  ),
  "utf8",
);

test("every app route permission is declared in the stocks IAM module", () => {
  const declared = new Set(manifest.permissions.catalog.map((entry) => entry.code));
  const referenced = new Set(
    [...routeManifest.matchAll(/with_required_permission\("([^"]+)"\)/gu)].map(
      (match) => match[1],
    ),
  );
  assert.ok(referenced.size > 0, "app route manifest must declare permissions");
  for (const permission of referenced) {
    assert.ok(declared.has(permission), `missing IAM permission: ${permission}`);
  }
});

test("stocks IAM module is complete and namespaced", () => {
  assert.equal(manifest.kind, "sdkwork.iam.module");
  assert.equal(manifest.moduleId, "stocks");
  assert.ok(manifest.permissions.catalog.every((entry) => entry.code.startsWith("stocks.")));
  assert.ok(
    manifest.permissions.catalog.every(
      (entry) => entry.status === "active" && entry.replacementCode === null,
    ),
  );
});
