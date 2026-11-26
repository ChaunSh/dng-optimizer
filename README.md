# DNG Optimizer

一个用 **Tauri 2 + 原生 JavaScript** 构建的桌面工具，界面遵循 **Material 3 Expressive** 设计语言。用来整理相机 / 手机产生的 DNG + JPG 配对：

1. **清理重复 JPG**：找出与 DNG 同名、且 EXIF 描述同一次拍摄的 JPG。
2. **重建全分辨率预览**：把 DNG 内嵌预览替换成原始分辨率。
   - 若存在同名同 EXIF 的 JPG，直接把这张 JPG 写进去作为预览，然后删除该 JPG；
   - 若没有可用 JPG，则把现有内嵌预览放大到原始分辨率。

> 原始 RAW 数据（CFA 数据、EXIF、GPS、XMP、MakerNotes、色彩矩阵等）完全不动：程序只在文件末尾追加一个新的预览 IFD，并把指向旧预览的 4 字节指针改成新偏移。

![主界面](docs/01-light.png)

| 详情与 EXIF 对照 | 深色模式 | 执行结果 |
| --- | --- | --- |
| ![详情](docs/02-detail.png) | ![深色](docs/03-dark.png) | ![完成](docs/04-done.png) |

---

## 处理规则

扫描所选文件夹（可选递归），按「同目录 + 同名（不区分大小写）」配对 `.dng` 与 `.jpg/.jpeg`：

| 情况 | 计划动作 |
| --- | --- |
| 有同名 JPG 且 EXIF 一致，JPG 尺寸 = 原始分辨率 | 仅删除 JPG |
| 有同名 JPG 且 EXIF 一致，JPG 尺寸不足或预览不是全尺寸 | 写入 JPG 预览 → 删除 JPG |
| 有同名 JPG 但 EXIF 不一致 | 重建预览（放大内嵌预览），**保留** JPG |
| 没有同名 JPG，内嵌预览小于原始分辨率 | 放大内嵌预览并写回 |
| 内嵌预览已经是原始分辨率 | 跳过 |
| 找不到可写入的内嵌预览（SubIFD / IFD0）或其他异常 | 跳过并给出原因 |

**EXIF 一致的判定**：拍摄时间、相机型号必须存在且一致；曝光时间、光圈、ISO、焦距、等效焦距、镜头、厂商在双方都存在时必须一致；可设置 0–10 秒的时间容差。兼容把 RATIONAL 写成两个整数（部分相机 / 软件会这样）的 EXIF。详情面板会逐字段展示比对结果。

**目标分辨率**：优先取 DNG 的 `DefaultCropSize`，其次 `ActiveArea`，最后取 RAW 图像尺寸。预览按「等比放大 + 居中裁切」精确匹配该尺寸，保证与 RAW 画幅一致。

## 安全性

- **写入前校验**：新文件先写到临时文件，重新解析并逐字节确认预览数据、预览尺寸、RAW IFD 偏移都没有变化，再原子替换原文件。
- **备份**：默认把原 DNG 复制到同目录 `.dngopt-backup/`（同名已存在则跳过），可在选项中关闭。
- **JPG 处理**：默认移入回收站，也可选「永久删除」或「保留」。
- **先计划后执行**：分析阶段只读，所有动作先列成计划，由你勾选后再执行。
- 扫描与执行都可随时停止；完成后保留可再次打开的结果摘要。

## 使用

1. 启动程序，拖入或选择包含 DNG 的文件夹。
2. 按需调整「处理选项」，点击 **开始分析**。
3. 在「处理计划」中查看每项动作、EXIF 对照与警告，取消勾选不想处理的项目。
4. 点击 **执行选中项**。完成后可直接打开文件夹查看结果。

命令行也支持直接打开某个文件夹：

```powershell
"DNG Optimizer.exe" --folder "D:\Photos\2026-05 京都"
```

## 构建

需要：Node.js ≥ 20、Rust ≥ 1.77、WebView2 Runtime（Windows 11 自带）。

`release/` 目录已经包含可直接使用的结果：

- `DNG Optimizer.exe`（便携版，需与 `WebView2Loader.dll` 放在一起）
- `DNG Optimizer_0.1.0_x64-setup.exe`（NSIS 安装包）

> 可执行文件没有代码签名，首次运行时 Windows SmartScreen 可能提示，选择「更多信息 → 仍要运行」即可。

从源码构建：

```powershell
npm install
.\build.ps1            # 构建并在 .\release 生成便携版
```

或手动构建：

```powershell
npm install
npm run build
cargo build --release --features custom-protocol --manifest-path src-tauri/Cargo.toml
# 产物：src-tauri\target\release\dng-optimizer.exe
# 需同时复制 target\release\build\webview2-com-sys\*\out\x64\WebView2Loader.dll 到 exe 旁
```

生成 NSIS 安装包（需要联网下载 NSIS）：

```powershell
npx tauri build
```

开发模式：

```powershell
npm run tauri dev
```

> `custom-protocol` 特性让发行版内嵌前端资源；开发模式则由 Vite 提供页面。

### Windows 工具链说明

默认使用 `x86_64-pc-windows-msvc` 最省事。若使用 **GNU 工具链**（MinGW-w64）：

- 需要把 MinGW 的 `bin` 加入 `PATH`；
- 项目路径**不能包含空格**，否则 `windres` 会把 `-I` 路径截断（Tauri 打包脚本的已知限制）。`build.ps1` 会自动在 `%TEMP%` 创建无空格 junction 绕过。

测试：

```powershell
cargo test -p dng-core --manifest-path src-tauri/Cargo.toml
```

测试素材由 `tools/make_testdata.py` 生成，覆盖 8 种布局：SubIFD 预览、IFD0 预览、未压缩预览、无预览、EXIF 不一致、JPG 尺寸不足、预览已是全尺寸等。另外用 [raw.pixls.us](https://raw.pixls.us/) 的 iPhone 7 Plus 真实 DNG 验证过：

- 852×640 内嵌预览 → 4032×3024 的放大重建；
- 与同名同 EXIF 的 JPG 配对 → 写入并删除 JPG；
- 重写后 Make/Model、ExifIFD、GPS 指针、色彩矩阵、MakerNote 均保留，tifffile / Pillow 可正常读取。

## 项目结构

```
src/                     前端（原生 JS + CSS，M3 Expressive 设计令牌）
  color.js               OKLCH 动态配色
  icons.js               内联图标
  api.js                 Tauri 桥接 + 浏览器演示数据
  main.js                界面与交互
  styles/                设计令牌 / 布局 / 组件 / 动效
src-tauri/               桌面外壳（Tauri 命令、窗口、进度事件）
  core/                  与 GUI 无关的核心库（可单独测试）
    tiff.rs              TIFF/DNG 解析（按需读取，不整文件载入）
    dng.rs               预览定位与重写（追加 IFD + 打补丁）
    jpeg.rs              JPEG 头解析 / EXIF 剥离 / 编解码
    exifcmp.rs           EXIF 语义比对
    pipeline.rs          扫描、计划、执行、缩略图
  src/lib.rs             命令、状态与启动参数
tools/                   图标、测试数据、截图与调试脚本
docs/                    界面截图
testdata/                合成测试素材
build.ps1                一键构建
```

## 已知限制

- 仅支持经典 TIFF 结构的 DNG；BigTIFF 会明确报错。
- 预览必须位于 SubIFD 或 IFD0；极少数只把预览放在 IFD1 的文件会被跳过并提示。
- 写入的预览统一为单条 baseline JPEG（`Compression=7`），与原文件的压缩方式无关。
- 若 DNG 声明了非默认方向（`Orientation != 1`），程序沿用原预览的方向约定并给出提示。
- 同名 JPG 只取分辨率/体积最大的一张；同时存在 `.JPG` 与 `.jpeg` 时不会全部删除。
- 标定用的合成素材不含厂商私有 MakerNotes；真实文件的验证依赖「不搬迁任何原有偏移」这一策略。

## 第三方

- [Tauri](https://tauri.app/) · [image](https://crates.io/crates/image) · [kamadak-exif](https://crates.io/crates/kamadak-exif) · [jpeg-encoder](https://crates.io/crates/jpeg-encoder) · [trash](https://crates.io/crates/trash)
