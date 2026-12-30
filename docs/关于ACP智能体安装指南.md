# 第一章 ACP
## Claude Code
### 安装
参考地址:    [https://code.claude.com/docs/zh-CN/quickstart](https://code.claude.com/docs/zh-CN/quickstart)

````code-group
```mac
# macOS、Linux、WSL
# 原生安装（推荐）
curl -fsSL https://claude.ai/install.sh | bash

# Homebrew
# Homebrew 提供两个 casks。claude-code 跟踪稳定发布渠道，通常比最新版本晚约一周，并跳过有重大回归的版本。
# claude-code@latest 跟踪最新渠道，在新版本发布时立即接收。
brew install --cask claude-code

# WinGet
brew install --cask claude-code
```
```windows
# 在 Windows 上，当您在 PowerShell 中时，您的提示符显示 PS C:\；当您在 CMD 中时，提示符显示 C:\（没有 PS）。
# Windows PowerShell：
irm https://claude.ai/install.ps1 | iex

# Windows CMD：
curl -fsSL https://claude.ai/install.cmd -o install.cmd && install.cmd && del install.cmd
```
````
安装命令在下载 Claude Code 期间不会显示进度。安装程序完成后，打开一个新的终端窗口并运行 claude --version。正常的安装会打印一个版本号。如果您的 shell 显示找不到 claude或无法识别，说明安装目录还不在您的 PATH 中：请参阅修复您的 PATH。

> [!CAUTION]
> **注意**
> 一、如果您看到 The token '&&' is not a valid statement separator，说明您在 PowerShell 中，而不是 CMD。如果您看到 'irm' is not recognized as an internal or external command，说明您在 CMD 中，而不是 PowerShell。
> 二、如果安装命令失败并显示 syntax error near unexpected token '<'、403 或其他任何错误，请参阅排查安装问题以匹配错误并获得修复方案和替代安装方法。
开始您的第一个会话
在任意项目目录中打开终端并启动 Claude Code：
```bash
cd /path/to/your/project
claude
```
首次使用时，Claude Code 会提示您登录。对于 Claude 订阅或 Console 账户，请按照提示在浏览器中完成身份验证。如果您已设置 ANTHROPIC_API_KEY 环境变量，并且在 Claude Code 询问是否使用该密钥时予以批准，Claude Code 将跳过登录提示。
### 卸载
Claude Code 的 Native 原生安装脚本，不需要 Node.js，安装位置全在当前用户的家目录下（不会写到 /usr/local 等系统目录，也不需要 sudo）：
| 内容 | 路径（macOS / Linux / WSL） |
|---|---|
| 可执行文件（入口） | `~/.local/bin/claude` |
| 程序本体 / 各版本 | `~/.local/share/claude` |
| 运行时状态 | `~/.local/state/claude` |
| 用户配置 | `~/.claude` 目录、`~/.claude.json` 文件 |
| 部分环境的配置 | `~/.config/claude` |
| 项目级配置（若有） | 项目目录下的 `.claude`、`.mcp.json` |

```
# 1. 删除程序本体
rm -f ~/.local/bin/claude
rm -rf ~/.local/share/claude

# 2. 删除配置、缓存与状态（这步才叫"彻底"）
rm -rf ~/.claude
rm -f ~/.claude.json
rm -rf ~/.local/state/claude
rm -rf ~/.config/claude
```

```
npm uninstall -g @anthropic-ai/claude-code   # 曾 npm 安装
brew uninstall claude-code                   # 曾 Homebrew 安装（视 formula 名而定）
```
