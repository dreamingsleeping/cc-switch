# WorkBuddy / CodeBuddy SDK integration

In Codex, add a provider from Account sign-in, choose WorkBuddy / CodeBuddy SDK, and complete official browser authorization. The shared Authorization Center manages the same SDK accounts. Domestic and international identities, credentials and worker profiles are separate; this release validates domestic SDK access only. Existing desktop app account management stays available.

The fixed SDK is @tencent-ai/agent-sdk 0.3.310 with CLI 2.189.0. Tokens remain in the current Windows user credential vault, with UTF-8 storage and legacy UTF-16 reading. Model capabilities come from the authenticated account directory. The SDK proposes tools; Codex executes them and returns results with the original call ID.

Credit consumption has not been benchmarked against the official client for equivalent tasks. No cost savings are claimed. The rejected fixed 64K compaction policy remains removed.
