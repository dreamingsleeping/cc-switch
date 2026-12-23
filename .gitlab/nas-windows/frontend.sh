#!/bin/sh
set -eu
. "$CI_PROJECT_DIR/.gitlab/nas-windows/phases.sh"
phase frontend.tools
export COREPACK_HOME=/work/cache/corepack-10.12.3
corepack enable
corepack prepare pnpm@10.12.3 --activate
phase frontend.ci_unit_tests
node --test .gitlab/nas-windows/upload_verified.test.mjs
phase frontend.dependencies
# This runner already mounts /work/cache. Avoid packing/unpacking the same store each job.
pnpm install --frozen-lockfile --prefer-offline --store-dir /work/cache/pnpm-10.12.3-node20-linux-amd64
phase frontend.typecheck
pnpm typecheck
phase frontend.tests
pnpm test:unit tests/components/QoderGatewayPanel.test.tsx src/config/codexProviderPresets.test.ts tests/components/AboutSection.test.tsx tests/lib/whatsNew.test.ts tests/components/QoderRequestUsage.test.tsx tests/components/CodexFormFields.qoderAccount.test.tsx tests/components/CodeBuddySdkAuthSection.test.tsx tests/components/WorkBuddyEditionSelect.test.tsx
pnpm test:unit tests/components/FetchedModelPicker.multiplier.test.tsx tests/components/SdkRuntimePanel.test.tsx
phase frontend.renderer
pnpm build:renderer
phase frontend.licenses
node .gitlab/nas-windows/collect_frontend_licenses.mjs node_modules nas-licenses/frontend
