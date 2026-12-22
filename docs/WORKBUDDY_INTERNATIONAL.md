# 国际 SDK 登录测试版（4.0.76）

Codex → 添加供应商 → 账号登录 → WorkBuddy / CodeBuddy SDK（国际订阅）。该入口只显示国际账号，重新登录沿原地区发起；授权中心复用相同账号状态。国内入口和已保存账号保留。

官方国际及国内TS文档均使用@tencent-ai/agent-sdk。固定SDK0.3.310/CLI2.189.0，官方authenticate环境external，国内internal；固定CLI国际product端点www.codebuddy.ai，CLI互联网环境public。包名相同不证明账号权益相同，模型目录和调用以实际国际账号核验。

官方依据：https://www.codebuddy.ai/docs/zh/cli/sdk-typescript 、https://www.codebuddy.cn/docs/cli/sdk-typescript 。

这是用于用户手动更新后登录的测试交付。国际真实目录、文本、Codex工具同call_id往返仍待登录后测试；通过后再进行最终验收版多NAS打包发布。没有国际收费验证、旧任务重放或更换国内账号；额度尚未与官方客户端比较。
