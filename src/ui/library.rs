use super::{Action, Cx, Desktop, Filter, btn, col, fill, hint, icon, primary, row, title};
use gpui::{
    Div, FontWeight, ObjectFit, RenderImage, StyledImage, Window, div, img, linear_color_stop,
    linear_gradient, prelude::*, px, rgb, rgba,
};
use std::sync::Arc;

struct Entry<'a> {
    id: &'a str,
    name: &'a str,
    info: String,
    summary: String,
    image: Option<&'a Arc<RenderImage>>,
    native: bool,
    download: bool,
}

pub fn size_text(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1048576.)
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

impl Desktop {
    fn entries(&self) -> Vec<Entry<'_>> {
        let mut list: Vec<_> = self
            .prefs
            .games
            .iter()
            .map(|g| Entry {
                id: &g.build.hash,
                name: &g.build.title,
                info: format!(
                    "Windows  ·  v{}  ·  {}",
                    g.build.version,
                    size_text(g.build.bytes)
                ),
                summary: format!(
                    "来自 {}   ·   已玩 {} 分钟",
                    g.source,
                    self.prefs
                        .minutes
                        .get(&g.build.hash)
                        .copied()
                        .unwrap_or_default()
                ),
                native: true,
                download: false,
                image: self
                    .catalog
                    .games
                    .iter()
                    .find(|site| site.exe_hash() == Some(g.build.hash.as_str()))
                    .and_then(|site| self.catalog.covers.get(&site.slug)),
            })
            .collect();
        list.extend(
            self.catalog
                .games
                .iter()
                .filter(|g| {
                    !g.native()
                        || !self
                            .prefs
                            .games
                            .iter()
                            .any(|installed| g.exe_hash() == Some(installed.build.hash.as_str()))
                })
                .map(|g| Entry {
                    id: &g.slug,
                    name: &g.title,
                    info: if g.native() {
                        format!(
                            "Windows  ·  {}  ·  @{}",
                            size_text(g.file_size_bytes),
                            g.author_username
                        )
                    } else {
                        format!("网页游戏  ·  {} 次游玩", g.play_count)
                    },
                    summary: g.summary.clone(),
                    native: g.native(),
                    download: g.native(),
                    image: self.catalog.covers.get(&g.slug),
                }),
        );
        list
    }
    fn banner(&self, g: &Entry<'_>, width: f32, cx: &Cx) -> Div {
        let favorite = self.prefs.stars.contains(g.id);
        let mut bg = div()
            .relative()
            .w_full()
            .flex_none()
            .h(px(if width < 850. { 238. } else { 282. }))
            .rounded(px(16.))
            .overflow_hidden()
            .bg(rgb(0x22234c));
        if let Some(art) = g.image {
            bg = bg.child(
                img(art.clone())
                    .absolute()
                    .inset_0()
                    .rounded(px(16.))
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            );
        } else {
            bg = bg.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(16.))
                    .bg(linear_gradient(
                        120.,
                        linear_color_stop(rgb(0x1a2748), 0.),
                        linear_color_stop(rgb(0x7355d8), 1.),
                    ))
                    .child(
                        div()
                            .absolute()
                            .right(px(60.))
                            .top(px(24.))
                            .child(icon("game", 194., 0xb9afff)),
                    ),
            );
        }
        let windows = self
            .catalog
            .games
            .iter()
            .find(|site| !site.native() && site.slug == g.id)
            .and_then(|site| site.exe_hash());
        let label = if g.download {
            "下载到本机"
        } else if self.player.as_ref().is_some_and(|p| p.slug == g.id) {
            "继续游戏"
        } else if !g.native && self.player.is_some() {
            "结束当前并启动"
        } else if windows.is_some() {
            "在线游玩"
        } else if self.running.contains(g.id) {
            "游戏运行中"
        } else {
            "开始游戏"
        };
        bg.child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(16.))
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(rgba(0x0a1021fc), 0.04),
                    linear_color_stop(rgba(0x0a102100), 0.87),
                )),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(16.))
                .bg(linear_gradient(
                    0.,
                    linear_color_stop(rgba(0x080b1a98), 0.),
                    linear_color_stop(rgba(0x080b1a00), 0.85),
                )),
        )
        .child(
            col()
                .absolute()
                .inset_0()
                .justify_end()
                .p(px(if width < 850. { 22. } else { 32. }))
                .gap(px(10.))
                .text_color(rgb(0xffffff))
                .child(
                    title(g.name.to_owned(), if width < 850. { 28. } else { 34. })
                        .truncate()
                        .font_weight(FontWeight::BOLD),
                )
                .child(
                    row()
                        .gap(px(8.))
                        .child(icon(if g.native { "game" } else { "users" }, 16., 0xcbd0eb))
                        .child(hint(g.info.clone(), 0xe2e5f4)),
                )
                .child(
                    div()
                        .w(px((width * 0.51).min(490.)))
                        .line_height(px(22.))
                        .text_size(px(14.))
                        .text_color(rgb(0xe5e8f8))
                        .line_clamp(2)
                        .child(g.summary.clone()),
                )
                .child(
                    row()
                        .gap(px(10.))
                        .mt(px(9.))
                        .child(
                            btn(
                                "launch",
                                label,
                                if g.download {
                                    Action::Download(g.id.into())
                                } else {
                                    Action::Play(g.id.into())
                                },
                                cx,
                            )
                            .h(px(42.))
                            .px(px(22.))
                            .bg(rgb(0x6453e7))
                            .hover(|s| s.bg(rgb(0x695ae4)))
                            .child(icon(
                                if g.download { "download" } else { "play" },
                                18.,
                                0xffffff,
                            ))
                            .child(title(label, 15.)),
                        )
                        .when_some(windows, |row, hash| {
                            let installed = self.prefs.games.iter().any(|g| g.build.hash == hash);
                            let (label, action, glyph) = if installed {
                                ("启动 Windows 版", Action::Play(hash.into()), "play")
                            } else {
                                ("下载 Windows 版", Action::Download(g.id.into()), "download")
                            };
                            row.child(
                                btn("native-optional", label, action, cx)
                                    .h(px(42.))
                                    .bg(rgba(0xffffff26))
                                    .hover(|s| s.bg(rgba(0xffffff42)))
                                    .child(icon(glyph, 17., 0xffffff))
                                    .child(label),
                            )
                        })
                        .child(
                            btn("star", "切换收藏", Action::Star(g.id.into()), cx)
                                .size(px(42.))
                                .px_0()
                                .bg(rgba(0xffffff24))
                                .hover(|s| s.bg(rgba(0xffffff42)))
                                .child(icon(
                                    "star",
                                    20.,
                                    if favorite { 0xffce58 } else { 0xffffff },
                                )),
                        )
                        .child(
                            btn("bug", "反馈问题", Action::Report(g.id.into()), cx)
                                .h(px(42.))
                                .bg(rgba(0xffffff1a))
                                .hover(|s| s.bg(rgba(0xffffff35)))
                                .child(icon("bug", 17., 0xf1f3fc))
                                .child("反馈问题"),
                        ),
                ),
        )
    }

    pub(super) fn library(&self, w: &Window, cx: &Cx) -> Div {
        let t = self.theme();
        let width = f32::from(w.viewport_size().width) - Self::left(w) - 48.;
        let cols = if width < 750. {
            3
        } else if width < 1240. {
            4
        } else {
            5
        };
        let gap = 16.;
        let card_w = (width - (cols - 1) as f32 * gap) / cols as f32;
        let query = self.search.read(cx).content.trim().to_lowercase();
        let mut games = self.entries();
        games.retain(|g|match self.filter{
            Filter::All=>true,Filter::Native=>g.native && !g.download,Filter::Stars=>self.prefs.stars.contains(g.id),Filter::Recent=>self.prefs.recent.iter().any(|s|s==g.id)
        }&&g.name.to_lowercase().contains(&query));
        if self.filter == Filter::Recent {
            games.sort_by_key(|g| self.prefs.recent.iter().position(|s| s == g.id));
        }
        let selected = games
            .iter()
            .find(|g| g.id == self.featured)
            .or_else(|| games.first());
        let mut body = col()
            .id("shelf")
            .track_scroll(&self.library_scroll)
            .overflow_y_scroll()
            .flex_1()
            .w_full()
            .px(px(24.))
            .py(px(22.))
            .gap(px(20.));
        if let Some(g) = selected {
            body = body.child(super::slide(
                self.banner(g, width, cx),
                format!("banner-{}", g.id),
                14.,
            ));
        }
        let mut header = row()
            .w_full()
            .h(px(38.))
            .flex_none()
            .gap(px(6.))
            .child(title("我的游戏", 19.))
            .child(t.muted(format!("{}", games.len())).mr(px(10.)));
        for (filter, name) in [
            (Filter::All, "全部"),
            (Filter::Native, "本机"),
            (Filter::Stars, "收藏"),
            (Filter::Recent, "最近"),
        ] {
            let active = self.filter == filter;
            header = header.child(
                btn(name, name, Action::Filter(filter), cx)
                    .h(px(32.))
                    .px(px(10.))
                    .text_color(rgb(if active { t.accent } else { t.sub }))
                    .when(active, |b| b.bg(rgb(t.selected)))
                    .hover(move |b| b.bg(rgb(t.hover)))
                    .child(name),
            );
        }
        body = body.child(
            header
                .child(fill())
                .child(
                    row()
                        .w(px(if width < 820. { 144. } else { 192. }))
                        .bg(rgb(t.raised))
                        .pl(px(10.))
                        .rounded(px(8.))
                        .child(icon("search", 16., t.sub))
                        .child(fill().ml(px(6.)).child(self.search.clone())),
                )
                .child(
                    btn("add", "添加游戏", Action::Import, cx)
                        .bg(rgb(t.raised))
                        .hover(move |b| b.bg(rgb(t.hover)))
                        .child(icon("plus", 16., t.accent))
                        .child("添加游戏"),
                ),
        );
        if games.is_empty() {
            let (message, action) = if self.loading {
                ("正在同步 Games Hub 游戏目录…", None)
            } else if !query.is_empty() {
                ("找不到匹配的游戏，请修改搜索词。", None)
            } else {
                match self.filter {
                    Filter::All => (
                        "游戏目录暂不可用，可刷新或添加本地 EXE。",
                        Some(Action::Refresh),
                    ),
                    Filter::Native => ("选择独立 EXE，把游戏添加到本机。", Some(Action::Import)),
                    Filter::Stars => ("点击游戏旁的星标，即可在这里找到它。", None),
                    Filter::Recent => ("启动过的游戏会按时间显示在这里。", None),
                }
            };
            body = body.child(
                col()
                    .items_center()
                    .justify_center()
                    .gap(px(16.))
                    .h(px(240.))
                    .child(icon("game", 50., t.accent))
                    .child(t.muted(message))
                    .when_some(action, |d, a| {
                        d.child(primary(
                            if self.filter == Filter::Native {
                                "选择 EXE"
                            } else {
                                "重新同步"
                            },
                            a,
                            cx,
                        ))
                    }),
            );
        }
        for group in games.chunks(cols) {
            let mut line = row().gap(px(gap)).flex_none().w_full();
            for g in group {
                let active = selected.is_some_and(|s| s.id == g.id);
                let mut cover = row()
                    .w_full()
                    .h(px(card_w * 0.56))
                    .rounded(px(11.))
                    .overflow_hidden()
                    .justify_center()
                    .bg(rgb(t.raised))
                    .border_2()
                    .border_color(if active { rgb(t.accent) } else { rgb(t.bg) });
                if let Some(art) = g.image {
                    cover = cover.child(
                        img(art.clone())
                            .size_full()
                            .rounded(px(9.))
                            .object_fit(ObjectFit::Cover),
                    );
                } else {
                    cover = cover.child(icon("game", 44., t.accent));
                }
                let id = g.id.to_owned();
                line = line.child(
                    btn(
                        format!("tile-{id}"),
                        g.name.to_owned(),
                        Action::Select(id),
                        cx,
                    )
                    .flex_col()
                    .w(px(card_w))
                    .h_auto()
                    .items_start()
                    .justify_start()
                    .gap(px(6.))
                    .p_0()
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(cover)
                    .child(
                        row()
                            .px(px(3.))
                            .gap(px(6.))
                            .w_full()
                            .child(title(g.name.to_owned(), 15.).flex_1().truncate())
                            .when(self.prefs.stars.contains(g.id), |d| {
                                d.child(icon("star", 15., t.accent))
                            }),
                    )
                    .child(t.muted(g.info.clone()).px(px(3.)).w_full().truncate()),
                );
            }
            body = body.child(line);
        }
        div().flex().flex_1().min_h_0().child(body)
    }
}
