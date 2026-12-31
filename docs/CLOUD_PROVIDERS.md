# Markd 云盘接入指南：四种自定义云盘怎么选、怎么配

> 对应功能：设置 → 云盘 → 云盘提供方（自定义云盘）。本指南面向使用者，帮助你按自己的条件在 **SFTP / WebDAV / S3 兼容对象存储 / 本地挂载目录** 四种方式中选一个，并把服务器或存储准备好。

无论选哪一种，数据都保存在**你自己的存储**里，不占 Markd 账号配额；Markd 客户端只读写你自己存储中的 `<根>/Markd/users/<用户目录>/` 这一个目录（目录层级由 Markd 自动创建，见文末「用户云目录」）。

---

## 1. 先选类型：一张表决定

| | 方式一：SFTP | 方式二：WebDAV | 方式三：S3 兼容对象存储 | 方式四：本地挂载目录 |
| --- | --- | --- | --- | --- |
| 典型对象 | 自己的 Linux 云服务器、开启 SSH 的 NAS | 群晖 / 威联通 / Nextcloud / Alist / 坚果云 / 自建 WebDAV 服务 | 阿里 OSS、腾讯 COS、火山 TOS、Cloudflare R2、自建 MinIO | 已挂载到电脑的 NAS（SMB / NFS）或本机目录、移动硬盘 |
| 服务器要准备什么 | **几乎不用装东西**：只要 SSH 能登录、sftp 子系统可用、账号对目标目录有读写权限 | 需要有一个 WebDAV 服务在跑（NAS 自带，或在服务器上装一个） | 云厂商直接开通即可；自建则需装 MinIO / rustfs 等并建桶 | 不需要服务器端配置，只要把远程目录挂载到本机 |
| 需要 Markd 官方后端吗 | 不需要 | 不需要 | 不需要 | 不需要 |
| 上手难度 | ★ 最简单（有服务器就能用） | ★★ 要先把 WebDAV 服务跑起来 | ★★ 云厂商稍简单，自建要装服务 | ★ 有 NAS 就很省事 |
| 速度 / 秒开 | 走 SSH 通道，首次打开较慢；**命中本地缓存后秒开** | 走 HTTPS，多数支持分段读、条件写，体验好 | 直连对象存储，延迟最低、最稳定 | **等同本地磁盘，最快** |
| 断线重连 / 防火墙 | 放通 22 端口（或自定义端口） | 放通 443 / 80（或自定义端口） | 放通 9000 等端口，或直接用厂商 HTTPS 地址 | 无 |
| 最适合 | **只有一台云服务器、想存文档** | **家里/公司有 NAS，或已在用 Nextcloud/坚果云** | **想要高可用、多端低延迟，或用对象存储** | **NAS 能挂到本机、主要在同一网络使用** |

**快速决策：**

- 我有一台云服务器，只想把文档放上去 → **方式一：SFTP**（推荐，服务器保持现状即可）。
- 我在用群晖 / 威联通 / TrueNAS / Nextcloud / 坚果云 / Alist → **方式二：WebDAV**。
- 我想存到阿里 OSS / 腾讯 COS / 火山 TOS / R2，或者自己搭了 MinIO → **方式三：S3**。
- 我的 NAS 就在局域网里，平时在家/公司用得多，也可以用 SMB/NFS 挂载到电脑 → **方式四：本地挂载目录**。

---

## 2. 通用准备与通用流程（四种方式都一样）

### 2.1 先想好三件事

| 项目 | 说明 | 默认 |
| --- | --- | --- |
| 根位置 | 你的存储里允许 Markd 放文件的目录（云服务器上的路径 / WebDAV 根 / 桶名 / 本地挂载点） | 由你填 |
| 根前缀 | 根位置下用来区分用途的一级目录名，可改 | `Markd` |
| 用户目录名 | 每个用户独立的子目录名。**同一账号在多台电脑上用同一个云盘时，要填相同的用户目录名**；留空会自动生成 `u_xxxxxx` | 自动生成 |

最终 Markd 只会在：`<根位置>/<根前缀>/users/<用户目录名>/` 里读写。

### 2.2 在 Markd 里的统一操作步骤

1. 打开 **设置 → 云盘**，找到「云盘提供方（自定义云盘）」。
2. 在「添加云盘」里选择类型（本地挂载目录 / WebDAV / S3 兼容对象存储 / SFTP），填写对应字段（见第 3 章各方式）。
3. 点「保存」，列表中会出现该云盘，并显示它将要使用的云目录（`根前缀/users/用户目录`）。
4. 点 **「测试连接」**，查看每一步结果：连接并列出目录 → 写入探针文件 → 读回比对 → 分段读取 → 条件写 → 删除探针。全绿即可（个别能力标注「降级」属正常，见第 5 章）。
5. 点 **「初始化用户目录」**：客户端会自动创建 `notes/`、`assets/`、`.markd/`（含 `workspace.json`、`manifest.json`、`locks/`、`versions/`）等，不需要你手工建目录。
6. 点 **「设为当前」** 把它设为当前云盘。
7. 回到首页 **云文件 → Markd 云盘**，即可看到文件列表、上传/下载/新建文件夹/重命名/删除/历史版本；打开文档时会优先读本地缓存，未缓存时再从你的云盘下载。

> 小提示：同一账号可以添加多个云盘（如「公司服务器」「家里 NAS」），同一时刻只有一个「当前云盘」参与自动同步，其余可用于浏览或手动操作。

---

## 3. 四种方式逐一说明

### 方式一：SFTP（自有 Linux 云服务器，最省事）

**适合**：有一台 Linux 云服务器（阿里云/腾讯云/华为云/自建 VPS 均可），已经能用 SSH 登录。

#### 3.1 服务器要准备的

只需要三件事，**不需要装任何额外软件、不需要 Docker、不需要 Markd 后端**：

1. **SSH 服务在跑，且 sftp 子系统开启**（OpenSSH 默认开启）。检查：
   ```bash
   systemctl status sshd
   grep -i "^Subsystem" /etc/ssh/sshd_config      # 默认应为：Subsystem sftp /usr/libexec/openssh/sftp-server
   ```
2. **一个用来放笔记的账号和目录，并保证该账号有读写权限**。推荐新建专用账号，不要直接用 root：
   ```bash
   useradd -m -s /bin/bash markd
   mkdir -p /home/markd/notes && chown -R markd:markd /home/markd/notes
   # 给该账号设置密码（或下面用密钥登录）
   passwd markd
   ```
   建议（可选）：把该账号限制在家目录里，避免它接触服务器其他文件：
   ```bash
   # /etc/ssh/sshd_config 末尾追加
   Match User markd
       ChrootDirectory /home/markd
       ForceCommand internal-sftp
       PasswordAuthentication no
   # 注意：ChrootDirectory 及其上级目录必须属 root 且不可被其他用户写
   systemctl reload sshd
   ```
3. **安全组 / 防火墙放通 22 端口**（或你在 sshd 里改的自定义端口）。

**登录方式**：密码或私钥都支持。用私钥更安全：在本地电脑 `ssh-keygen -t ed25519` 生成后，把 `~/.ssh/id_ed25519.pub` 追加到服务器的 `/home/markd/.ssh/authorized_keys`（权限 600），Markd 里填私钥路径即可，密码留空。

#### 3.2 Markd 表单怎么填

| 字段 | 填什么 | 示例 |
| --- | --- | --- |
| 名称 | 自己起的名字 | 我的云服务器 |
| 主机 | 服务器公网 IP 或域名 | `203.0.113.10` |
| 端口 | SSH 端口，默认 22 | `22` |
| 根路径 | 允许 Markd 放文件的起始目录（**绝对路径，不要写 `~`**） | `/home/markd` 或 `/data/markd`（留空表示 `/`，非 root 账号通常无权限，建议填写） |
| 用户名 | 上面准备的账号 | `markd` |
| 密码 | 账号密码；用私钥时可留空 | |
| 私钥路径 | 可选，本地私钥文件绝对路径 | `/Users/me/.ssh/id_ed25519` |
| 根前缀 | 保持默认即可 | `Markd` |
| 用户目录 | 留空自动生成；多台电脑共用同一云盘时填同一个值 | `u_1042` |

保存后依次点「测试连接」→「初始化用户目录」→「设为当前」。之后服务器上会出现：

```
/home/markd/Markd/users/u_xxxxxx/{notes, assets, .markd}
```

#### 3.3 常见问题

- **连接超时**：安全组/防火墙没放通端口，或地址填错。
- **认证失败**：账号/密码错误；或服务器禁用了密码登录（`PasswordAuthentication no`）而你仍用密码 → 改用私钥。
- **写入失败 / 权限不足**：根路径不存在，或该账号对根路径没有写权限 → `chown` 给该账号，或选一个可写目录。
- **能写但覆盖文件失败**：请确认使用最新版 Markd（已修复 OpenSSH 目标文件已存在时 rename 失败的问题）。
- **SFTP 不支持条件写**：测试连接中「条件写」会提示「If-Match 生效但 If-None-Match 未生效」，Markd 会自动改用租约文件（`.markd/locks/`）防并发覆盖，属正常降级。

---

### 方式二：WebDAV（NAS 自带 / Nextcloud / 坚果云 / 自建）

**适合**：NAS 已开启 WebDAV，或你在用 Nextcloud、Alist、坚果云等支持 WebDAV 的服务；也可以在云服务器上自己起一个 WebDAV 服务。

#### 3.1 三种来源

**A. NAS 自带（群晖 / 威联通 / TrueNAS）**：在 NAS 的控制面板里启用 WebDAV 服务（群晖：套件中心安装 WebDAV Server；威联通：控制台 → 网络和文件服务 → WebDAV），记下端口（常见 5005/5006，HTTPS 用 5006），并确认该账号对目标共享文件夹有读写权限。**不需要你初始化环境**，NAS 已经在跑服务。

**B. 现成网盘**：如坚果云（在账户安全里生成「应用密码」，地址一般填 `https://dav.jianguoyun.com/dav`）、Nextcloud（`https://你的域名/remote.php/dav`，根路径填 `files/<用户名>`）。

**C. 在 Linux 云服务器上自建**：服务器本身不带 WebDAV，需要装一个。最轻量的是 Python 的 wsgidav：

```bash
# Rocky / RHEL 系
dnf install -y python3-pip
# Debian / Ubuntu 系
# apt-get install -y python3-pip

python3 -m pip install --break-system-packages wsgidav cheroot

mkdir -p /srv/markd-webdav
cat > /etc/wsgidav.yaml <<'EOF'
host: 0.0.0.0
port: 8081
provider_mapping:
  "/": "/srv/markd-webdav"
simple_dc:
  user_mapping:
    "*":
      "markd":
        password: "换成你的强密码"
http_authenticator:
  accept_basic: true
  accept_digest: false
  default_to_digest: false
verbose: 1
EOF

nohup wsgidav --config=/etc/wsgidav.yaml >/tmp/wsgidav.log 2>&1 &
```

生产环境建议给 wsgidav 配 systemd 常驻，并在前面加 Nginx / Caddy 做 HTTPS 反向代理（Basic 认证走明文 HTTP 不安全；若只在家用局域网，内网 HTTP 也可接受）。安全组放通对应端口。

#### 3.2 Markd 表单怎么填

| 字段 | 填什么 | 示例 |
| --- | --- | --- |
| 名称 | 自己起的名字 | 家里 NAS |
| 服务地址 | WebDAV 的入口 URL（写到 WebDAV 根） | `https://nas.example.com:5006`、`https://dav.jianguoyun.com/dav` |
| 根路径 | 服务地址下的子目录，可留空 | 群晖共享文件夹名 `Notes`；Nextcloud 填 `files/用户名` |
| 用户名 | WebDAV 账号 | `markd` |
| 密码 | WebDAV 密码 / 应用密码 | |
| 根前缀 | 默认 `Markd` | `Markd` |
| 用户目录 | 留空自动生成；多设备共用请填同一个值 | `u_1042` |

实际访问地址 = `服务地址` + `/` + `根路径` + `/` + `根前缀/users/用户目录`。

#### 3.3 常见问题

- **401 / 403**：账号密码错误；或该账号对根路径没有权限；坚果云需使用「应用密码」而不是登录密码。
- **301 / 404**：服务地址少了路径（如 Nextcloud 需要带 `/remote.php/dav`）或多了末尾斜杠；根路径填错。
- **证书错误**：服务地址用了自签名证书的 HTTPS 时，建议给 NAS 配正规证书（Let's Encrypt），或局域网先用 HTTP 地址测试。
- **分段读取 / 条件写提示「降级」**：部分 WebDAV 实现不支持 Range 或 `If-Match`，Markd 会自动降级为整文件读 / 租约文件，仍可正常使用。

---

### 方式三：S3 兼容对象存储（阿里 OSS / 腾讯 COS / 火山 TOS / R2 / MinIO）

**适合**：想用云厂商对象存储获得稳定低延迟，或已/想自建 MinIO 这类 S3 服务。

#### 3.1 云厂商对象存储（推荐直接开通）

以阿里 OSS 为例（腾讯 COS、火山 TOS、Cloudflare R2 同理）：

1. 在控制台创建一个 **Bucket**（私有读写），记下 Bucket 名和所在地域（如 `oss-cn-hangzhou`）。
2. 在 RAM 访问控制里创建一个子账号，只授予该 Bucket 的读写权限（最小权限），生成 **AccessKey ID / AccessKey Secret**。
3. 记下该 Bucket 的外网 Endpoint（如 `https://oss-cn-hangzhou.aliyuncs.com`）。

#### 3.2 自建 MinIO（放在自己的云服务器上）

```bash
mkdir -p /srv/minio/data
cd /srv/minio
curl -fsSL -o minio https://dl.min.io/server/minio/release/linux-amd64/minio && chmod +x minio
# 如果官方下载地址访问慢或返回 410，可换用其他 S3 兼容服务（如 rustfs）或先从本机下载后 scp 上传

export MINIO_ROOT_USER=markdadmin
export MINIO_ROOT_PASSWORD='换成强密码'
nohup ./minio server /srv/minio/data --address :9000 --console-address :9001 >/tmp/minio.log 2>&1 &
```

然后浏览器打开 `http://服务器IP:9001` 进入控制台（用上面的账号密码），**创建一个 Bucket**（如 `markd`），在 Access Keys 里创建一个 Access Key / Secret Key 给 Markd 用。安全组放通 9000 端口（客户端访问用）和 9001（控制台，可选）。

#### 3.3 Markd 表单怎么填

| 字段 | 填什么 | 示例 |
| --- | --- | --- |
| 名称 | 自己起的名字 | 阿里云 OSS |
| 服务地址 | 对象存储 Endpoint | `https://oss-cn-hangzhou.aliyuncs.com` 或 `http://服务器IP:9000` |
| Bucket | 桶名 | `markd` / `my-notes` |
| Region | 地域（云厂商按控制台填；MinIO 可填任意值） | `oss-cn-hangzhou` / `us-east-1` |
| Access Key | AccessKey ID | |
| Secret Key | AccessKey Secret | |
| 寻址方式 | Path-Style：MinIO / 自建服务通常勾选；云厂商 OSS/COS/TOS 按控制台推荐（一般可不勾） | |
| 根前缀 | 默认 `Markd` | `Markd` |
| 用户目录 | 留空自动生成；多设备共用请填同一个值 | `u_1042` |

保存后同样「测试连接」→「初始化用户目录」→「设为当前」。桶里的目录前缀为：`<根前缀>/users/<用户目录>/`。

---

### 方式四：本地挂载目录（NAS 用 SMB/NFS 挂到电脑，或本机目录 / 移动硬盘）

**适合**：NAS 在家或公司局域网，电脑已把它的共享目录挂载成本地路径。读写等同本地磁盘，速度最快，且不需要任何网络协议配置或服务端搭建。

#### 4.1 怎么把 NAS 挂到电脑（一次性操作）

- **macOS**：Finder → 前往 → 连接服务器（⌘K）→ 输入 `smb://192.168.1.10/共享名` → 输入 NAS 账号密码挂载；或命令行：
  ```bash
  mkdir -p ~/nas-notes && mount_smbfs //用户名@192.168.1.10/共享名 ~/nas-notes
  ```
- **Windows**：文件资源管理器 → 映射网络驱动器 → `\\192.168.1.10\共享名`。
- **Linux**：`mount -t cifs //192.168.1.10/共享名 /mnt/nas-notes -o username=xxx,password=xxx`（NFS 用 `mount -t nfs`）。

挂载后确认你可以在访达/资源管理器里读写那个目录即可，**服务器端不需要任何额外配置**。

#### 4.2 Markd 表单怎么填

| 字段 | 填什么 | 示例 |
| --- | --- | --- |
| 名称 | 自己起的名字 | 家里 NAS |
| 本地目录 | 挂载点/文件夹的绝对路径，可点「选择…」直接选 | `/Volumes/Public`（macOS）、`Z:\`（Windows）、`/mnt/nas-notes`（Linux）、或本机 `~/Documents/Notes` |
| 根前缀 | 默认 `Markd` | `Markd` |
| 用户目录 | 留空自动生成；多设备共用请填同一个值 | `u_1042` |

#### 4.3 注意事项

- 两台电脑挂载同一个 NAS 目录并共用同一云盘时，用户目录名要填一致，才能看到同一套文件。
- 电脑休眠/离开局域网后挂载点会失效：Markd 会提示连接失败，等重新连上 NAS 后再同步即可。
- 如果 NAS 本身长期在线、你又有多台设备（包括不在同一局域网的设备），更推荐用 NAS 自带的 WebDAV 或 S3（第 2、3 章）。

---

## 4. 速度与「秒开」说明

- **打开云端文档的加速对四种方式完全一致**：只要该文档在本地缓存（工作副本）里且未过期，Markd 直接读本地文件打开（零网络，通常几十毫秒内）；修改保存后自动在后台同步。
- 未缓存的文档首次打开：
  - 本地挂载目录 → 等同本地文件，最快；
  - S3、支持 Range 的 WebDAV → 首段优先 + 分片下载，边下边可读；
  - SFTP、不支持 Range 的 WebDAV → 整文件下载后打开。
- 想要更流畅：在 设置 → 云盘 里保持「同步总开关」「自动同步」开启，缓存上限按需调大（100 MB ~ 5 GB），并保持「列表空闲时预取」开启。

---

## 5. 「测试连接」结果怎么看

测试连接会依次执行并展示 6 步：

1. **连接并列出目录** —— 地址/端口/账号密码是否正确。
2. **写入探针文件** —— 是否有写权限。
3. **读回并比对** —— 读权限与内容一致性。
4. **分段读取（Range）** —— 支持则未缓存文档可边下边读；不支持会标「降级为整文件读」，仍可用。
5. **条件写（If-Match / If-None-Match）** —— 支持则并发保护更可靠；不支持会标「将使用租约文件」，属正常降级。
6. **删除探针文件** —— 清理测试文件。

只要没有红色失败项就能用；出现「降级」字样不是错误。

---

## 6. 安全建议

- **优先密钥登录**（SFTP）或用专用应用密码（WebDAV / S3 子账号密钥），不要在日常使用 root 或主账号密钥。
- **最小权限**：S3 的 AccessKey 只授权那一个 Bucket；SFTP 专用账号最好 chroot 到它自己的目录；WebDAV 账号只授权目标共享文件夹。
- **公网传输尽量走 HTTPS**（WebDAV 反代加证书；SFTP 本身加密；云厂商对象存储默认 HTTPS）。
- 凭证保存在本机 `~/.markd/cloud/providers.json`，敏感字段用本机密钥加密后存储，不会写进日志，退出登录也不会被清除；请不要把该文件或私钥分享给别人。
- `.markd/` 是引擎私有目录（清单、锁、版本历史），请勿手工修改或删除；`notes/` 下的 `.md` 都是明文，你可以随时用其他工具直接查看和编辑。

---

## 7. 常见问题（FAQ）

**Q：云盘目录需要我手动建吗？**
A：不需要。填好连接信息后点「初始化用户目录」，Markd 会自动创建 `<根>/<根前缀>/users/<用户目录>/` 以及下面的 `notes/`、`assets/`、`.markd/`。

**Q：会占用 Markd 账号的云盘配额吗？**
A：不会。自定义云盘只受你自己的服务器/存储容量限制。

**Q：两台电脑怎么看到同一批文件？**
A：两台都添加同一个云盘、填相同的**根前缀**和**用户目录**（不要各自留空自动生成不同的 `u_xxxxxx`），然后分别「测试连接」即可；不要两台同时点「初始化用户目录」新建不同目录。

**Q：初始化时提示目录已被其他账号占用？**
A：说明这个用户目录已经属于另一个工作空间（`workspace.json` 绑定的是别的账号标识）。换一个用户目录名即可，或确认这是你自己的目录后再处理。

**Q：删掉云盘配置会删掉云端文件吗？**
A：不会。删除配置只移除本机记录，你存储里的文件原封不动。

**Q：用哪种方式最稳？**
A：同一局域网/本机 → 本地挂载目录或 WebDAV；只有云服务器 → SFTP；追求低延迟与高可用、或已在用对象存储 → S3。

---

## 附录：用户云目录结构

```
<根位置>/
└── Markd/                      ← 根前缀（可改）
    └── users/
        └── u_xxxxxx/           ← 用户目录（同一账号多设备共用同一个）
            ├── notes/          ← 你可见的 Markdown 明文文件树
            │   ├── 工作/周报.md
            │   └── 读书笔记.md
            ├── assets/         ← 文档引用的附件
            └── .markd/         ← 引擎私有目录（勿手工修改）
                ├── workspace.json
                ├── manifest.json
                ├── manifest.bak
                ├── locks/
                ├── versions/
                └── trash/
```
