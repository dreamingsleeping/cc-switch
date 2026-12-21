# 润趣特别版构建与发布

> 2026-12-21 当前发布约束：用户已暂停 T099 的固定 64,000 Token 自动压缩上限，等待有来源的调研方案。它不是当前已接受政策，后续版本不得直接携带发布。额度耗尽提示、账号重复登记和令牌轮换等独立修复授权继续保留；不得因此替用户更换模型/账号或发起收费验证。发布流水线检查桌面与最终 sidecar，发现该固定上限即停止产品发布。
>
> 已公开的 4.0.72、4.0.73 包内包含该阈值，这是历史发布事实；已有发布及更新通道如何处置待用户明确选择，不以暂停后续发布冒充已撤回。以下旧构建输入按其版本时点理解，当前输入以发布工作流与 Release `source.json` 为准。

代码在现有 main 上维护，GitLab 保存一份源码。GitLab 检查通过后通过仓库专用 SSH Deploy Key 推送 GitHub。主分支同步不会发布版本，推送 `runqu-v<版本号>` 标签后才由 GitHub Actions 构建并发布 Windows x64 MSI。

GitHub 仓库为 https://github.com/dreamingsleeping/cc-switch 。上游为 https://github.com/farion1231/cc-switch 。首次合并包含官方 v4.0.59，以及 fork 已有的后续 11 条提交，截止 `7f64fc268a7396f9aa012f4437d171b37801a9f2`。保留上游历史，不强推 main。

## 构建输入

4.0.71 发布时，Gateway 运行组件复用已经打包发布的 4.0.69 资源，SHA256 为 `20b0d2ad5c1405cfbd7d356b2f6efe11d039509ae44574eb5b8a76e7e7db6c41`。它作为私有草稿 Release `runqu-build-inputs-4.0.69` 的历史构建输入保存，由同仓库的 Actions 令牌下载。草稿不能发布，也不能删除。后续版本使用各自经核验的独立归档，不以这段历史记录代替当前版本的输入。

这份运行组件包含固定版本的 Node、Bun、双区 SDK、Worker 和 Gateway 脚本。它们不进入 Git 源码。首次流水线只从源码重新构建桌面前后端，Gateway 沿用这份固定资源。以后修改 Gateway 或升级 SDK 时，需要重新生成、检查并更新构建输入及摘要，不能仅修改桌面版本号。

本机完整打包仍可从父项目执行 `scripts/stage-qoder-sidecar.ps1 -SourceRoot <父项目目录>`。独立 CI 使用 `-Archive <归档路径> -ArchiveSha256 <固定摘要>`，两种方式生成相同安装包资源。

## 凭据和发布

- GitHub 人工令牌仅保存在发布机的 Windows 凭据管理器，不传入 GitLab CI。
- GitLab 使用受保护的文件变量 `RUNQU_GITHUB_SSH_KEY` 和 `RUNQU_GITHUB_KNOWN_HOSTS`。前者只允许写本 GitHub 仓库，后者固定 GitHub 官方 SSH 主机公钥。
- NAS 需要代理访问 GitHub 时，可在 GitLab 设置受保护变量 `RUNQU_GITHUB_PROXY_CONNECT`，格式为 `主机:端口`。SSH 使用官方 `ssh.github.com:443`。
- 原更新私钥保存在 GitHub 加密 Secret `TAURI_SIGNING_PRIVATE_KEY`。更换托管地址不更换签名身份。它是应用更新签名，不代表 Windows Authenticode 代码签名证书。
- 原上游 CI、Release 和 R2 同步工作流保留源码；fork 的发布由 `release-runqu.yml` 负责，避免误跑官方的多平台签名和发布流程。

普通 `workflow_dispatch` 只上传检查后的构建产物。版本发布使用受保护的 GitLab 标签 `runqu-v<版本号>`。版本号须与 package.json、Cargo.toml、Cargo.lock、tauri.conf.json 一致，并补充应用内更新摘要。

## 更新通道迁移

4.0.71 起正式使用 https://github.com/dreamingsleeping/cc-switch/releases/latest/download/latest.json 。下载只接受本仓库的 Release 安装包及 GitHub 官方资产域名的 HTTPS 重定向，签名继续由 Tauri 更新器验证。

已经安装的 4.0.69 只认识旧 GitLab 下载地址。过渡版必须同时发布到旧通道，且旧清单仍指向旧通道里的同一个签名 MSI。用户手动完成一次正常更新后，后续版本才能通过 GitHub 更新。不要把旧清单直接指向 GitHub，这会被旧版本的地址检查拒绝。

用户手动更新并重新打开客户端。CI 成功、签名通过及安装包解包检查不等于已经在用户机器完成安装或真实聊天验收。

## 已有标签的构建恢复

若失败发生在 CI 工具安装或测试运行器等环节，修正主分支的工作流后，可手动运行 `Runqu Windows release` 并填写 `release_tag`。流程取该已存在标签的应用源码，验证标签与应用版本一致，完整检查后发布到同一标签。旧失败记录和标签不改写。留空仍只生成构建产物。

发布资产 `source.json` 分别记录实际检出的应用源码提交和执行工作流的提交，便于核对两者。nextest 使用官方固定 Windows ZIP，由 PowerShell 校验 SHA256 并解压，避免对 Git Bash 的额外解压工具依赖。

## 2026-12-21 compatible rollback after sourced review

The next release removes both fixed 64000 overrides and restores pre-T099 configuration generation, preserving lower explicit limits. Existing 75% / character-based bounds remain compatibility approximations, not an official or cost-optimal policy. No bridge budget is widened to the native 90% maximum. The release block for the rejected fixed policy remains active. Quota messages, account reuse and usage reporting stay independent. No paid A/B or SDK upgrade is part of this change.
