import {expect, it} from "vitest";
import release from "./run7-release.json";
import pkg from "../../package.json";
it("keeps the monotonic installer version separate from the upstream baseline", () => {
  expect(release.internalVersion).toBe(pkg.version);
  expect(release.upstreamVersion).not.toBe(release.internalVersion);
  expect(release.revision).toBeGreaterThan(0);
  expect(release.upstreamCommit).toMatch(/^[a-f0-9]{40}$/);
});
