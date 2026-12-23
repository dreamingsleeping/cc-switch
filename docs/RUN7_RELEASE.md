# run7.cc 润趣特别版构建与发布

维护者：dreamingsleeping。公司：南京润趣网络科技有限公司 / Nanjing Hopefun Network Technology Co.,Ltd.

## 发布规则

- 正式名称为 `CC Switch (润趣特别版 · run7.cc) v<版本号>`，发行标签按最新规则仍为 `runqu-v<版本号>`，已有标签不移动。文件名中的旧品牌使用 `run7`，展示品牌使用 `run7.cc`。
- 历史正式版的旧标签及下载 URL 保留兼容，不改写历史、安装包或签名。4.0.76的历史标签另有登录前缀；客户端按实际版本选择正确发布页。
- 只公开正式客户端发行，不创建 SDK 组件或构建输入 Release。旧 SDK 组件已归档；4.0.80用户须先升级客户端，再使用4.0.81起的官方 SDK 独立更新。
- GitLab保留源码并编排检查；原生Windows构建/封装、原签名、完整MSI ICE、SDK摘要、包内许可与匿名下载验证通过后正式发布GitHub。旧GitHub构建工作流已退役；改名后的入口仅保留不可执行的手动占位，不触发第二次构建。
- 依赖缓存与整包缓存均须校验输入和摘要；失败阶段独立重跑，不清理原失败记录，不重复上传相同已验证文件。保留必要测试及扫描门禁。

## SDK 与许可

最终SDK归档按 `.gitlab/nas-windows/sidecar-input.json` 固定；接线变化即使 SDK 版本不变，也须更新归档及摘要。四项SDK按地区隔离，工具仍由Codex执行。不得加入固定64K强制压缩上限，不自动换账号、重放请求或运行收费测试。

润趣拥有版权且有权授权的原创部分采用 MIT + NO CLAUDE（MITNC-1.0）；上游保留MIT，第三方许可与旧授权不变。安装包必须包含LICENSE、LICENSE-MITNC-1.0、LICENSING.md与依赖NOTICE，并在MSI解包后核正文。Qoder Credits尚未与原版同条件、同目标比较，不宣称省费。

[正式发行](https://github.com/dreamingsleeping/cc-switch/releases) · [许可范围](../LICENSING.md)
