---
name: "Games Hub Desktop"
description: "Windows 原生游戏库与常驻服务器频道。"
colors:
  primary: "#6152db"
  launch: "#6453e7"
  primary-hover: "#695ae4"
  focus: "#5845c8"
  white: "#ffffff"
  favorite: "#ffce58"
  dark-rail: "#101117"
  dark-side: "#191b24"
  dark-bg: "#20232e"
  dark-raised: "#2a2e3b"
  dark-hover: "#34394a"
  dark-line: "#373b49"
  dark-ink: "#f4f5fb"
  dark-sub: "#abb2c6"
  dark-accent: "#b5adff"
  dark-selected: "#383552"
  dark-green: "#64e2b2"
  dark-error: "#ff9999"
  light-rail: "#e2e4ee"
  light-side: "#f0f1f8"
  light-bg: "#fafaff"
  light-raised: "#ffffff"
  light-hover: "#e6e8f4"
  light-line: "#ced2e2"
  light-ink: "#1e2131"
  light-sub: "#525b72"
  light-accent: "#5343c9"
  light-selected: "#e4e1ff"
  light-green: "#007354"
  light-error: "#ac2c3b"
typography:
  banner:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "34px"
    fontWeight: 700
  banner-compact:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "28px"
    fontWeight: 700
  panel:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "24px"
    fontWeight: 600
  channel:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "22px"
    fontWeight: 600
  library:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "19px"
    fontWeight: 600
  section:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "17px"
    fontWeight: 600
  title:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "15px"
    fontWeight: 600
  body:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "14px"
    fontWeight: 400
  paragraph:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: "22px"
  input:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: "30px"
  hint:
    fontFamily: "Microsoft YaHei UI"
    fontSize: "13px"
    fontWeight: 400
rounded:
  control: "8px"
  cover-image: "9px"
  cover: "11px"
  server-selected: "14px"
  banner: "16px"
  server: "22px"
spacing:
  tile: "6px"
  icon-label: "7px"
  filter: "10px"
  control: "12px"
  column: "16px"
  row: "20px"
  shelf: "24px"
  panel: "30px"
components:
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.white}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0px 12px"
  button-primary-hover:
    backgroundColor: "{colors.primary-hover}"
  button-secondary:
    backgroundColor: "{colors.dark-raised}"
    textColor: "{colors.dark-ink}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0px 12px"
  button-secondary-light:
    backgroundColor: "{colors.light-raised}"
    textColor: "{colors.light-ink}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0px 12px"
  button-launch:
    backgroundColor: "{colors.launch}"
    textColor: "{colors.white}"
    typography: "{typography.title}"
    rounded: "{rounded.control}"
    height: "42px"
    padding: "0px 22px"
  button-icon:
    size: "32px"
    rounded: "{rounded.control}"
    padding: "0px"
  button-focus:
    backgroundColor: "{colors.focus}"
    textColor: "{colors.white}"
  server-selected:
    size: "44px"
    rounded: "{rounded.server-selected}"
    backgroundColor: "{colors.primary}"
    textColor: "{colors.white}"
  channel-selected:
    backgroundColor: "{colors.dark-selected}"
    textColor: "{colors.dark-ink}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0px 12px"
  channel-selected-light:
    backgroundColor: "{colors.light-selected}"
    textColor: "{colors.light-ink}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0px 12px"
  filter-selected:
    backgroundColor: "{colors.dark-selected}"
    textColor: "{colors.dark-accent}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    height: "32px"
    padding: "0px 10px"
  filter-selected-light:
    backgroundColor: "{colors.light-selected}"
    textColor: "{colors.light-accent}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    height: "32px"
    padding: "0px 10px"
  input:
    backgroundColor: "{colors.dark-raised}"
    textColor: "{colors.dark-ink}"
    typography: "{typography.input}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0px 10px"
  input-light:
    backgroundColor: "{colors.light-raised}"
    textColor: "{colors.light-ink}"
    typography: "{typography.input}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0px 10px"
  cover:
    rounded: "{rounded.cover}"
    backgroundColor: "{colors.dark-raised}"
  cover-light:
    rounded: "{rounded.cover}"
    backgroundColor: "{colors.light-raised}"
  banner:
    textColor: "{colors.white}"
    typography: "{typography.banner}"
    rounded: "{rounded.banner}"
    height: "282px"
    padding: "32px"
  banner-compact:
    textColor: "{colors.white}"
    typography: "{typography.banner-compact}"
    rounded: "{rounded.banner}"
    height: "238px"
    padding: "22px"
---

# Design System: Games Hub Desktop

## Overview

**Creative North Star: "游戏库和队友同屏"**

启动时先验证账号，无有效会话时仅显示登录与注册界面。登录后进入游戏库。左侧沿用 Discord 的服务器、文字频道和语音频道布局，右侧沿用 Steam 的游戏库管理方式。玩家浏览封面、切换筛选或准备启动游戏时，仍能看到所在服务器和语音状态。

游戏封面提供画面的主色。冷灰底色把服务器、频道和内容区分开，紫色标明当前选择与主要操作。切换深浅主题时，选中游戏的横幅保持深色遮罩和白字。

**Key Characteristics:**

- 服务器与频道常驻左侧，个人资料和语音开关固定在频道栏底部。
- 选中的封面与上方横幅对应，启动、收藏和反馈集中在横幅左下方。
- 设置和版本管理使用分组标题、说明与行尾操作。

## Colors

深浅主题共用操作色。主题色以 `dark-` 和 `light-` 为前缀，对应 `src/ui.rs` 的两组 Theme。

### Primary

**The Selection Rule.** 导航和筛选项用选中底色衬托强调色。主操作和当前服务器用实心紫底配白字。

- 通用主按钮使用 `primary`，横幅启动按钮使用 `launch`。两者悬停时共用 `primary-hover`。
- `accent` 用于选中图标、封面边框和聚焦的输入框。文字频道选中时，频道名使用正文色。
- 独立图标见 `assets/mark.svg`。紫色渐变底上的白色对话框包含手柄按键，右上角有薄荷绿圆点。

### Secondary

- `green` 标记连接、已加入的语音、成功提示和添加服务器入口。`error` 标记错误消息和运行文件前的风险提示。
- `favorite` 仅用于横幅中已收藏的星标。列表里的收藏星标使用主题强调色。

### Neutral

`rail`、`side`、`bg` 从左到右依次变亮。`raised` 用于次按钮与输入框，`hover` 用于悬停反馈，`line` 分隔栏目与设置行。`ink` 和 `sub` 分别承担正文和说明。

## Typography

GPUI 根视图设置 Microsoft YaHei UI。界面以 14 px 为基准，按用途选字号。尺寸均为逻辑像素。

### Hierarchy

| 用途 | 字号与字重 | 排版 |
| --- | --- | --- |
| 当前游戏 | 34 或 28 px，700 | 单行截断 |
| 页面与频道 | 24、22 px，600 | 分别用于独立页面和聊天记录开头 |
| 列表与分组 | 19、17 px，600 | 区分游戏列表和表单分组 |
| 条目与操作 | 15 px，600 | 游戏名、设置项、启动按钮 |
| 正文与说明 | 14、13 px，400 | 聊天正文和横幅简介行高 22 px，单行输入行高 30 px |

## Layout

窗口最小尺寸为 980 × 640 px。顶部导航与左侧服务器名称栏同高 62 px。服务器列表、频道列表与主内容独立滚动。

| 判断依据 | 条件 | 布局 |
| --- | --- | --- |
| 窗口宽度 | 小于 1150 px | 频道栏从 224 缩到 182 px，导航间距从 10 缩到 3 px |
| 窗口宽度 | 大于 1080 px | 聊天右侧显示 188 px 成员栏 |
| 游戏库可用宽度 | 小于 750、750 至不足 1240、至少 1240 px | 分别为 3、4、5 列 |
| 游戏库可用宽度 | 小于 850 px | 横幅从 282 缩到 238 px，内边距从 32 缩到 22 px，标题改用紧凑字号 |
| 游戏库可用宽度 | 小于 820 px | 搜索框从 192 缩到 144 px |

游戏库可用宽度等于窗口宽度减去左侧两栏总宽和 48 px 水平边距。列间距 16 px，行间距 20 px。主内容上下各留 22 px，设置和表单页四周留 30 px。

## Elevation & Depth

界面用底色明度和 1 px 分隔线区分层级，无投影。按钮按下时不透明度降到 75%。

**The Cover Rule.** 游戏图像铺满横幅，左侧与底部叠加深色渐变。游戏名、简介和操作靠左下对齐。

## Shapes

按钮、输入框和导航项共用 8 px 圆角。游戏封面外框圆角 11 px，图片内角 9 px，横幅圆角 16 px。头像为圆形。44 px 的服务器缩写按钮从圆形切换到 14 px 圆角表示选中。

## Components

- **导航与频道**　顶部选项高 40 px，频道行高 36 px，图标与频道名间隔 11 px。语音频道展开成员列表，当前加入的频道在行尾显示信号图标。
- **按钮**　通用按钮高 36 px，左右各留 12 px，图标与标签相距 7 px。小图标按钮为 32 px 见方。键盘焦点使用深紫底色，按 Tab 或 Shift+Tab 移动焦点。
- **输入与筛选**　普通输入框以 1 px 边框显示焦点变化。搜索框带放大镜，配合高 32 px 的全部、本机、收藏、最近四个筛选项。
- **游戏横幅**　简介宽度取可用宽度的 51%，上限 490 px。启动、收藏和反馈按钮高 42 px。缺图时用蓝紫渐变和手柄图标。
- **游戏条目**　封面高度为卡宽的 56%，图片等比填充并裁切。无图时用控件底色和 44 px 手柄图标。封面、游戏名与详情各隔 6 px，长文本单行截断。
- **设置与通知**　设置行上下各留 12 px，左侧放名称和说明，右侧放操作。成功与错误消息显示在顶部导航下方，右端可关闭。

## Do's and Don'ts

### Do:

- **Do** 切换主页面时保留 72 px 服务器栏和相邻频道栏。
- **Do** 用 2 px 强调色边框标出当前游戏，并让横幅同步显示该游戏。
- **Do** 用图标配合文字说明语音状态，频道成员缩进 34 px。

### Don't:

- **Don't** 不要按窗口总宽直接计算游戏列数，先扣除左栏和两侧各 24 px 的边距。
- **Don't** 不要在空结果中保留旧横幅，按搜索词或当前筛选说明原因。
- **Don't** 不要让横幅简介超过两行。
