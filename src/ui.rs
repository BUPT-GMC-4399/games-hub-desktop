mod library;
mod login;
mod pages;

use crate::{Desktop, Filter, Page, actions::Action, input::TextInput};
use gpui::{
    Context, Div, Entity, Focusable, FontWeight, KeyDownEvent, Render, Role, SharedString,
    Stateful, Window, div, img, prelude::*, px, rgb, svg,
};
use std::sync::atomic::Ordering::Relaxed;

type Cx<'a> = Context<'a, Desktop>;
type Button = Stateful<Div>;

#[derive(Clone, Copy)]
struct Theme {
    rail: u32,
    side: u32,
    bg: u32,
    raised: u32,
    hover: u32,
    line: u32,
    ink: u32,
    sub: u32,
    accent: u32,
    selected: u32,
    green: u32,
    error: u32,
}
const DARK: Theme = Theme {
    rail: 0x101117,
    side: 0x191b24,
    bg: 0x20232e,
    raised: 0x2a2e3b,
    hover: 0x34394a,
    line: 0x373b49,
    ink: 0xf4f5fb,
    sub: 0xabb2c6,
    accent: 0xb5adff,
    selected: 0x383552,
    green: 0x64e2b2,
    error: 0xff9999,
};
const LIGHT: Theme = Theme {
    rail: 0xe2e4ee,
    side: 0xf0f1f8,
    bg: 0xfafaff,
    raised: 0xffffff,
    hover: 0xe6e8f4,
    line: 0xced2e2,
    ink: 0x1e2131,
    sub: 0x525b72,
    accent: 0x5343c9,
    selected: 0xe4e1ff,
    green: 0x007354,
    error: 0xac2c3b,
};
const PRIMARY: u32 = 0x6152db;
fn row() -> Div {
    div().flex().flex_row().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}
fn fill() -> Div {
    div().flex_1().min_w_0()
}
fn title(s: impl Into<SharedString>, size: f32) -> Div {
    div()
        .text_size(px(size))
        .font_weight(FontWeight::SEMIBOLD)
        .child(s.into())
}
fn hint(s: impl Into<SharedString>, color: u32) -> Div {
    div()
        .text_size(px(13.))
        .text_color(rgb(color))
        .child(s.into())
}
fn icon(name: &str, size: f32, color: u32) -> gpui::Svg {
    let path = match name {
        "git" => {
            "M6 7a2.5 2.5 0 1 0 0-5 2.5 2.5 0 1 0 0 5 M6 22a2.5 2.5 0 1 0 0-5 2.5 2.5 0 1 0 0 5 M18 8a2.5 2.5 0 1 0 0-5 2.5 2.5 0 1 0 0 5 M6 7v10M18 8q0 5-6 5t-6 4"
        }
        "library" => "M3 4h4v16H3z M11 4v16 M15 5l4-1 3 15-4 1z",
        "plus" => "M12 5v14M5 12h14",
        "chat" => "M5 4h14q2 0 2 2v9q0 2-2 2H10l-6 4v-4q-1 0-1-2V6q0-2 2-2zM8 9h8M8 13h4",
        "hash" => "M5 9h16M3 15h16M10 3L6 21M18 3l-4 18",
        "voice" => "M3 9h4l5-5v16l-5-5H3zM16 8q4 4 0 8M19 4q7 8 0 16",
        "mic" => "M9 6a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0zM5 11a7 7 0 0 0 14 0M12 18v3M9 21h6",
        "muted" => {
            "M9 6a3 3 0 0 1 6 0v6M9 10v2a3 3 0 0 0 5 2M5 11a7 7 0 0 0 12 6M12 18v3M9 21h6M3 3l18 18"
        }
        "headset" => "M3 15v-3a9 9 0 0 1 18 0v3M3 14h4v6H5q-2 0-2-2zM21 14h-4v6h2q2 0 2-2z",
        "users" => {
            "M14 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0M2 20v-1q0-4 8-4t8 4v1M17 4q6 4 0 8M20 15q3 1 3 5"
        }
        "studio" => "M8 6l-6 6 6 6M16 6l6 6-6 6M14 3l-4 18",
        "settings" => {
            "M10 2h4l.8 2.7 2 .9 2.6-1.2 2.1 3.8-2.1 1.9v3.8l2.1 1.9-2.1 3.8-2.6-1.2-2 .9L14 22h-4l-.8-2.7-2-.9-2.6 1.2-2.1-3.8 2.1-1.9v-3.8L2.5 8.2l2.1-3.8 2.6 1.2 2-.9z M15.4 12a3.4 3.4 0 1 0-6.8 0 3.4 3.4 0 1 0 6.8 0"
        }
        "down" => "M6 9l6 6 6-6",
        "search" => "M18 10.5a7.5 7.5 0 1 0-15 0 7.5 7.5 0 1 0 15 0M16 16l5 5",
        "play" => "M6 4l14 8-14 8z",
        "game" => {
            "M8 5h8q4 0 5 7l1 5q0 5-5 1l-2-2H9l-2 2q-5 4-5-1l1-5q1-7 5-7M6 11h4M8 9v4M16 12h.1M18 10h.1"
        }
        "star" => "M12 2l3 6.5 7 1-5 5 1.3 7-6.3-3.4-6.3 3.4 1.3-7-5-5 7-1z",
        "bug" => {
            "M7 8h10v8a5 5 0 0 1-10 0z M9 8V6a3 3 0 0 1 6 0v2M7 11L3 8M17 11l4-3M3 14h4M17 14h4M7 17l-4 3M17 17l4 3M12 14v6"
        }
        "refresh" => "M21 4v6h-6M3 20v-6h6M4 9a8.5 8.5 0 0 1 16-1M4 16a8.5 8.5 0 0 0 16-1",
        "x" => "M6 6l12 12M6 18L18 6",
        "upload" => "M12 16V3M6 9l6-6 6 6M3 15v5h18v-5",
        "download" => "M12 3v13M6 10l6 6 6-6M3 17v4h18v-4",
        "clock" => "M21 12a9 9 0 1 0-18 0 9 9 0 1 0 18 0M12 7v5l4 2",
        "send" => "M3 4l19 8-19 8 3-8zM6 12h16",
        "signal" => "M4 18v-2M9 18v-6M14 18V8M19 18V4",
        "sun" => {
            "M17 12a5 5 0 1 0-10 0 5 5 0 1 0 10 0M12 2v2M12 20v2M2 12h2M20 12h2M5 5l1 1M18 18l1 1M19 5l-1 1M6 18l-1 1"
        }
        "moon" => "M21 13a9 9 0 1 1-10-10 8 8 0 0 0 10 10z",
        "external" => "M14 4h6v6M20 4L10 14M10 5H5v14h14v-5",
        "link" => "M10 14l4-4M7 11l-3 3a4 4 0 0 0 6 6l3-3M17 13l3-3a4 4 0 1 0-6-6l-3 3",
        "back" => "M20 12H4M11 5l-7 7 7 7",
        "logout" => "M9 4H4v16h5M10 12h11M16 7l5 5-5 5",
        _ => "M5 12h14M12 5v14",
    };
    let fill = if name == "play" { "black" } else { "none" };
    svg().data(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{path}" fill="{fill}" stroke="black" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.85"/></svg>"#).as_bytes()).size(px(size)).flex_none().text_color(rgb(color))
}

fn btn(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    action: Action,
    cx: &Cx,
) -> Button {
    row()
        .id(id.into())
        .role(Role::Button)
        .aria_label(label.into())
        .focusable()
        .tab_index(0)
        .focus_visible(|s| s.bg(rgb(0x5845c8)).text_color(rgb(0xffffff)))
        .cursor_pointer()
        .flex_none()
        .justify_center()
        .gap(px(7.))
        .rounded(px(8.))
        .h(px(36.))
        .px(px(12.))
        .whitespace_nowrap()
        .active(|s| s.opacity(0.75))
        .on_click(cx.listener(move |a, _, w, cx| a.go(action.clone(), w, cx)))
}
fn primary(label: &'static str, action: Action, cx: &Cx) -> Button {
    btn(label, label, action, cx)
        .bg(rgb(PRIMARY))
        .text_color(rgb(0xffffff))
        .hover(|s| s.bg(rgb(0x695ae4)))
        .child(label)
}
impl Theme {
    fn button(self, label: &'static str, action: Action, cx: &Cx) -> Button {
        btn(label, label, action, cx)
            .bg(rgb(self.raised))
            .hover(move |s| s.bg(rgb(self.hover)))
            .child(label)
    }
    fn small(self, name: &'static str, label: &'static str, action: Action, cx: &Cx) -> Button {
        btn(label, label, action, cx)
            .px_0()
            .size(px(32.))
            .hover(move |s| s.bg(rgb(self.hover)))
            .child(icon(name, 18., self.sub))
    }
    fn input(self, field: &Entity<TextInput>, w: &Window, cx: &Cx) -> Div {
        let focused = field.focus_handle(cx).is_focused(w);
        row()
            .min_w_0()
            .flex_1()
            .bg(rgb(self.raised))
            .rounded(px(8.))
            .px(px(10.))
            .border_1()
            .border_color(rgb(if focused { self.accent } else { self.line }))
            .child(field.clone())
    }
    fn muted(self, s: impl Into<SharedString>) -> Div {
        hint(s, self.sub)
    }
}
fn avatar(name: &str, size: f32) -> Div {
    let colors = [0x6454c6, 0x2b7776, 0x9b5477, 0x3368aa];
    let first = name.chars().next().unwrap_or('G');
    row()
        .justify_center()
        .rounded_full()
        .flex_none()
        .size(px(size))
        .bg(rgb(colors[first as usize % 4]))
        .text_color(rgb(0xffffff))
        .font_weight(FontWeight::SEMIBOLD)
        .child(first.to_uppercase().to_string())
}

impl Desktop {
    pub(crate) const TOP: f32 = 62.;
    pub(crate) fn left(w: &Window) -> f32 {
        if w.viewport_size().width < px(1150.) {
            254.
        } else {
            296.
        }
    }
    fn theme(&self) -> Theme {
        if self.prefs.light { LIGHT } else { DARK }
    }
    fn rail(&self, cx: &Cx) -> Div {
        let t = self.theme();
        let mut list = col()
            .id("servers")
            .overflow_y_scroll()
            .flex_1()
            .items_center()
            .w_full()
            .gap(px(12.));
        for (i, server) in self.prefs.servers.iter().enumerate() {
            let active = self.room.id == 0 && self.current == i;
            let mark = if server.name.starts_with("GMC") {
                "GM".into()
            } else {
                server.name.chars().take(2).collect::<String>()
            };
            list = list.child(
                btn(
                    format!("server-{i}"),
                    server.name.clone(),
                    Action::Server(i),
                    cx,
                )
                .size(px(44.))
                .px_0()
                .rounded(px(if active { 14. } else { 22. }))
                .font_weight(FontWeight::BOLD)
                .bg(rgb(if active { PRIMARY } else { t.raised }))
                .text_color(rgb(if active { 0xffffff } else { t.ink }))
                .hover(move |s| s.bg(rgb(0x695ae4)).text_color(rgb(0xffffff)))
                .child(mark),
            );
        }
        if self.room.id != 0 {
            list = list.child(
                btn("peer", "当前服务器", Action::Show(Page::Lobby), cx)
                    .size(px(44.))
                    .bg(rgb(PRIMARY))
                    .child(icon("users", 21., 0xffffff)),
            );
        }
        list = list.child(
            btn(
                "join",
                "创建或加入服务器",
                Action::Show(Page::AddServer),
                cx,
            )
            .size(px(44.))
            .rounded_full()
            .bg(rgb(t.raised))
            .hover(move |s| s.bg(rgb(t.hover)))
            .child(icon("plus", 23., t.green)),
        );
        col()
            .items_center()
            .bg(rgb(t.rail))
            .w(px(72.))
            .flex_none()
            .h_full()
            .py(px(12.))
            .gap(px(14.))
            .child(
                btn("home", "Games Hub", Action::Show(Page::Library), cx)
                    .size(px(46.))
                    .px_0()
                    .hover(|s| s.opacity(0.82))
                    .child(img(self.logo.clone()).size(px(46.))),
            )
            .child(div().w(px(32.)).h(px(1.)).bg(rgb(t.line)))
            .child(list)
            .child(t.small(
                if self.prefs.light { "moon" } else { "sun" },
                "切换外观",
                Action::Theme,
                cx,
            ))
            .child(t.small("settings", "打开设置", Action::Show(Page::Settings), cx))
    }
    fn sidebar(&self, w: &Window, cx: &Cx) -> Div {
        let t = self.theme();
        let s = self.room.state.read();
        let connected =
            self.room.hosting() || self.room.id != 0 && !self.room.disconnected.load(Relaxed);
        let mut channels = col()
            .id("channel-list")
            .flex_1()
            .overflow_y_scroll()
            .gap(px(3.))
            .px(px(10.))
            .pt(px(12.));
        for (voice, group, list) in [
            (false, "文字频道", &s.server.text),
            (true, "语音频道", &s.server.voice),
        ] {
            channels = channels.child(
                row()
                    .h(px(34.))
                    .flex_none()
                    .pl(px(6.))
                    .mt(px(if voice { 18. } else { 0. }))
                    .gap(px(6.))
                    .child(icon(if voice { "headset" } else { "chat" }, 15., t.sub))
                    .child(title(group, 13.).text_color(rgb(t.sub)))
                    .child(fill())
                    .when(self.room.id == 0, |r| {
                        r.child(t.small(
                            "plus",
                            if voice {
                                "创建语音频道"
                            } else {
                                "创建文字频道"
                            },
                            Action::Show(Page::AddChannel(voice)),
                            cx,
                        ))
                    }),
            );
            for name in list {
                let active = if voice {
                    s.members
                        .get(&self.room.id)
                        .is_some_and(|m| m.voice.as_ref() == Some(name))
                } else {
                    self.page == Page::Chat && self.channel == *name
                };
                let action = if voice {
                    Action::Voice(name.clone())
                } else {
                    Action::Chat(name.clone())
                };
                let glyph = if voice {
                    "voice"
                } else if name == "Bug 反馈" {
                    "bug"
                } else {
                    "hash"
                };
                let color = if active { t.accent } else { t.sub };
                channels = channels.child(
                    btn(format!("channel-{voice}-{name}"), name.clone(), action, cx)
                        .justify_start()
                        .w_full()
                        .gap(px(11.))
                        .text_color(rgb(if active { t.ink } else { t.sub }))
                        .when(active, |b| b.bg(rgb(t.selected)))
                        .hover(move |b| b.bg(rgb(t.hover)).text_color(rgb(t.ink)))
                        .child(icon(glyph, 18., color))
                        .child(fill().truncate().child(name.clone()))
                        .when(voice && active, |b| b.child(icon("signal", 15., t.green))),
                );
                if voice {
                    for member in s
                        .members
                        .values()
                        .filter(|m| m.voice.as_ref() == Some(name))
                    {
                        channels = channels.child(
                            row()
                                .pl(px(34.))
                                .gap(px(8.))
                                .h(px(30.))
                                .flex_none()
                                .child(avatar(&member.name, 22.))
                                .child(t.muted(member.name.clone()).truncate()),
                        );
                    }
                }
            }
        }
        let name = self.name();
        let audio = &self.room.audio;
        let muted = audio.muted.load(Relaxed);
        let deaf = audio.deaf.load(Relaxed);
        col()
            .w(px(Self::left(w) - 72.))
            .h_full()
            .flex_none()
            .bg(rgb(t.side))
            .border_r_1()
            .border_color(rgb(t.line))
            .child(
                btn("server", "服务器详情", Action::Show(Page::Lobby), cx)
                    .h(px(Self::TOP))
                    .px(px(18.))
                    .w_full()
                    .justify_between()
                    .rounded_none()
                    .border_b_1()
                    .border_color(rgb(t.line))
                    .hover(move |b| b.bg(rgb(t.hover)))
                    .child(title(s.server.name.clone(), 16.).truncate())
                    .child(icon("down", 16., t.sub)),
            )
            .child(channels)
            .child(
                col()
                    .px(px(14.))
                    .pb(px(16.))
                    .gap(px(10.))
                    .child(
                        row()
                            .gap(px(7.))
                            .child(icon("signal", 17., if connected { t.green } else { t.sub }))
                            .child(t.muted(format!(
                                "{} · {} 人",
                                if connected {
                                    if self.room.id == 0 && s.members.len() == 1 {
                                        "等待队友"
                                    } else {
                                        "P2P 已连接"
                                    }
                                } else if self.room.id == 0 {
                                    "本地服务器"
                                } else {
                                    "已断开"
                                },
                                s.members.len()
                            ))),
                    )
                    .when(self.room.id == 0, |panel| {
                        panel.child(
                            btn("invite", "邀请队友", Action::Invite, cx)
                                .bg(rgb(t.raised))
                                .hover(move |s| s.bg(rgb(t.hover)))
                                .child(icon("link", 16., t.accent))
                                .child("邀请队友"),
                        )
                    }),
            )
            .child(
                row()
                    .border_t_1()
                    .border_color(rgb(t.line))
                    .h(px(68.))
                    .px(px(10.))
                    .flex_none()
                    .child(
                        btn("profile", "账户设置", Action::Show(Page::Settings), cx)
                            .justify_start()
                            .px_0()
                            .flex_1()
                            .min_w_0()
                            .child(avatar(&name, 32.))
                            .child(
                                col()
                                    .min_w_0()
                                    .child(title(name, 13.).truncate())
                                    .child(hint("已登录", t.sub)),
                            ),
                    )
                    .child(
                        t.small(
                            if muted { "muted" } else { "mic" },
                            "切换麦克风",
                            Action::Mute,
                            cx,
                        )
                        .when(muted, |b| b.bg(rgb(t.selected))),
                    )
                    .child(
                        t.small("headset", "切换耳机静音", Action::Deaf, cx)
                            .when(deaf, |b| b.bg(rgb(t.selected))),
                    ),
            )
    }
    fn nav(&self, w: &Window, cx: &Cx) -> Div {
        let t = self.theme();
        let mut bar = row()
            .h(px(Self::TOP))
            .flex_none()
            .border_b_1()
            .border_color(rgb(t.line))
            .px(px(20.))
            .gap(px(if w.viewport_size().width < px(1150.) {
                3.
            } else {
                10.
            }));
        for (p, glyph, label) in [
            (Page::Library, "library", "游戏库"),
            (Page::Lobby, "users", "联机大厅"),
            (Page::Studio, "studio", "创作中心"),
            (Page::Settings, "settings", "设置"),
        ] {
            let active = self.page == p;
            let color = if active { t.accent } else { t.sub };
            bar = bar.child(
                btn(label, label, Action::Show(p), cx)
                    .h(px(40.))
                    .text_color(rgb(color))
                    .when(active, |b| {
                        b.bg(rgb(t.selected)).font_weight(FontWeight::SEMIBOLD)
                    })
                    .hover(move |b| b.bg(rgb(t.hover)))
                    .child(icon(glyph, 18., color))
                    .child(label),
            );
        }
        bar = bar.child(fill());
        if self.page == Page::Portal {
            return bar.child(primary("返回游戏库", Action::Show(Page::Library), cx));
        }
        if self.loading {
            bar = bar.child(t.muted("同步中…"));
        } else {
            bar = bar.child(t.small("refresh", "刷新游戏库", Action::Refresh, cx));
        }
        bar.child(
            btn(
                "account",
                "Games Hub 账户",
                Action::Web("/settings".into()),
                cx,
            )
            .bg(rgb(t.raised))
            .max_w(px(164.))
            .hover(move |b| b.bg(rgb(t.hover)))
            .child(icon("users", 16., t.sub))
            .child(div().truncate().child(self.account.display_name.clone())),
        )
    }
}

impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let t = self.theme();
        let page = match self.page {
            Page::Library => self.library(w, cx),
            Page::Chat => self.chat(w, cx),
            Page::Portal => {
                let _ = self.portal.bounds(w, Self::left(w), Self::TOP);
                div()
            }
            _ => self.panel(w, cx),
        };
        let mut content = col().h_full().min_w_0().flex_1().child(self.nav(w, cx));
        if self.page != Page::Portal {
            if let Some((msg, error)) = &self.notice {
                content = content.child(
                    row()
                        .px(px(22.))
                        .py(px(4.))
                        .gap_2()
                        .bg(rgb(t.raised))
                        .child(hint(msg.clone(), if *error { t.error } else { t.green }).flex_1())
                        .child(t.small("x", "关闭提示", Action::Dismiss, cx)),
                );
            }
            if let Some((n, total)) = self.progress {
                content = content.child(
                    t.muted(if total == 0 {
                        "正在上传私人草稿…".into()
                    } else {
                        format!("文件传输  {:.1}%", n as f64 * 100. / total as f64)
                    })
                    .px(px(24.))
                    .py(px(4.)),
                );
            }
        }
        row()
            .size_full()
            .bg(rgb(t.bg))
            .text_color(rgb(t.ink))
            .font_family("Microsoft YaHei UI")
            .text_size(px(14.))
            .on_key_down(cx.listener(
                |this, e: &KeyDownEvent, w, cx| match e.keystroke.key.as_str() {
                    "enter"
                        if this.page == Page::Chat
                            && this.composer.focus_handle(cx).is_focused(w) =>
                    {
                        this.go(Action::Post, w, cx)
                    }
                    "tab" if e.keystroke.modifiers.shift => w.focus_prev(cx),
                    "tab" => w.focus_next(cx),
                    "escape" => this.go(Action::Show(Page::Library), w, cx),
                    _ => {}
                },
            ))
            .child(self.rail(cx))
            .child(self.sidebar(w, cx))
            .child(content.child(page))
    }
}

#[cfg(feature = "capture")]
pub async fn capture(
    handle: gpui::WindowHandle<crate::auth::Gate>,
    cx: &mut gpui::AsyncApp,
) -> anyhow::Result<()> {
    use gpui::AppContext;
    use gpui::EntityInputHandler;
    let save = |cx: &mut gpui::AsyncApp, name: &str| -> anyhow::Result<()> {
        let image = cx.update_window(handle.into(), |_, w, cx| {
            w.refresh();
            w.draw(cx).clear(cx);
            w.render_to_image()
        })??;
        anyhow::ensure!(
            image.width() >= 900 && image.height() >= 600,
            "invalid render size"
        );
        image.save(format!("target/capture/{name}.png"))?;
        Ok(())
    };
    size_capture(handle, cx, 1400, 920)?;
    handle.update(cx, |gate, _, _| -> anyhow::Result<()> {
        anyhow::ensure!(gate.capture && gate.desktop.is_none() && !gate.busy);
        let portal = gate.portal.as_ref().expect("WebView2");
        anyhow::ensure!(portal.session()?.is_empty());
        anyhow::ensure!(portal.open("/play/test").is_err());
        anyhow::ensure!(!gate.root.join("library.json").exists());
        Ok(())
    })??;
    save(cx, "login")?;
    size_capture(handle, cx, 980, 640)?;
    handle.update(cx, |g, _, cx| {
        g.register = true;
        cx.notify()
    })?;
    save(cx, "register")?;
    handle.update(cx, |g, w, cx| g.github(w, cx))?;
    browser_url(handle, cx).await?;
    save(cx, "github")?;
    // Cancel the first attempt from the registration page and start over.
    handle.update(cx, |g, _, cx| {
        g.cancel_github(cx);
        assert!(g.desktop.is_none() && g.github.is_none() && g.register);
    })?;
    size_capture(handle, cx, 1400, 920)?;
    // Only the temporary, hidden capture profile uses the loopback auth fixture.
    let submit = |cx: &mut gpui::AsyncApp, password: &str| -> anyhow::Result<()> {
        handle.update(cx, |g, w, cx| {
            for (field, value) in [(&g.username, "test_user"), (&g.password, password)] {
                field.update(cx, |f, cx| {
                    f.reset(w, cx);
                    f.replace_text_in_range(None, value, w, cx);
                });
            }
            g.password.update(cx, |field, cx| {
                let text =
                    field.text_for_range(0..password.encode_utf16().count(), &mut None, w, cx);
                assert_eq!(
                    text.as_deref(),
                    Some("•".repeat(password.encode_utf16().count()).as_str())
                );
            });
            g.submit(w, cx);
        })?;
        Ok(())
    };
    submit(cx, "错误密码123")?;
    wait_auth(handle, cx).await?;
    handle.update(cx, |g, _, cx| {
        assert!(g.desktop.is_none() && g.error.is_some());
        assert!(g.password.read(cx).content.is_empty());
        g.register = false;
    })?;
    handle.update(cx, |g, w, cx| g.github(w, cx))?;
    let url = browser_url(handle, cx).await?;
    reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()?
        .get(url)
        .send()
        .await?
        .error_for_status()?;
    wait_auth(handle, cx).await?;
    let app = handle.update(cx, |g, _, _| {
        g.desktop
            .clone()
            .ok_or_else(|| anyhow::anyhow!("login failed: {:?}", g.error))
    })??;
    let start = std::time::Instant::now();
    while handle.update(cx, |_, _, cx| app.read(cx).loading)? {
        anyhow::ensure!(start.elapsed().as_secs() < 42, "catalog timed out");
        cx.background_executor()
            .timer(std::time::Duration::from_millis(100))
            .await;
    }
    handle.update(cx, |_, _, cx| -> anyhow::Result<()> {
        let a = app.read(cx);
        anyhow::ensure!(
            a.page == Page::Library && a.name() == "社区玩家",
            "startup failed"
        );
        let data = &a.catalog;
        anyhow::ensure!(
            !data.games.is_empty()
                && data
                    .games
                    .iter()
                    .all(|g| g.cover_url.is_none() || data.covers.contains_key(&g.slug)),
            "incomplete catalog"
        );
        Ok(())
    })??;
    for (name, p, light) in [
        ("library", Page::Library, false),
        ("light", Page::Library, true),
        ("settings", Page::Settings, true),
        ("chat", Page::Chat, false),
        ("lobby", Page::Lobby, false),
        ("create", Page::AddServer, false),
        ("narrow", Page::Library, true),
        ("narrow-settings", Page::Settings, false),
    ] {
        if name == "narrow" {
            size_capture(handle, cx, 980, 640)?;
        }
        handle.update(cx, |_, _, cx| {
            app.update(cx, |a, cx| {
                a.page = p;
                a.prefs.light = light;
                cx.notify();
            })
        })?;
        save(cx, name)?;
    }
    // Synthetic entries exercise the EXE screens without launching a program or publishing a game.
    size_capture(handle, cx, 1400, 920)?;
    handle.update(cx, |_, _, cx| {
        app.update(cx, |a, cx| {
            let hash = "ab".repeat(32);
            a.catalog.games.insert(
                0,
                crate::hub::Game {
                    id: uuid::Uuid::nil(),
                    slug: "echo-bay".into(),
                    title: "回声湾".into(),
                    summary: "2–8 人协作。听声辨位，与队友同时点亮两个声标。".into(),
                    tags: vec![],
                    play_count: 0,
                    like_count: 0,
                    cover_url: None,
                    file_size_bytes: 900_000,
                    kind: "windows_exe".into(),
                    entry_file: format!("{hash}.exe"),
                    author_username: "pilot".into(),
                },
            );
            a.featured = "echo-bay".into();
            a.page = Page::Library;
            a.pending = Some(crate::library::Installed {
                build: crate::library::Build {
                    title: "回声湾".into(),
                    version: "0.1.0".into(),
                    hash,
                    bytes: 900_000,
                },
                path: r"C:\Games\EchoBay.exe".into(),
                source: "Games Hub · @pilot".into(),
            });
            cx.notify();
        })
    })?;
    save(cx, "windows")?;
    for (p, name) in [(Page::Studio, "studio"), (Page::Confirm, "launch")] {
        handle.update(cx, |_, _, cx| {
            app.update(cx, |a, cx| {
                a.page = p;
                if p == Page::Studio {
                    a.prefs.install(a.pending.clone().unwrap());
                }
                cx.notify();
            })
        })?;
        save(cx, name)?;
    }
    let room = handle.update(cx, |_, _, cx| app.read(cx).room.clone())?;
    room.host(false).await?;
    handle.update(cx, |gate, w, cx| {
        // Overlap a valid check and sign-out. The old response must be ignored.
        gate.poll(w, cx, true);
        app.update(cx, |a, cx| -> anyhow::Result<()> {
            a.go(Action::Leave, w, cx);
            anyhow::ensure!(room.stop.is_cancelled() && !a.room.hosting());
            a.mcp = Some(crate::mcp::Link::open(0, a.shared())?);
            a.go(Action::Logout, w, cx);
            Ok(())
        })
    })??;
    handle.update(cx, |g, _, cx| -> anyhow::Result<()> {
        let a = app.read(cx);
        anyhow::ensure!(
            g.desktop.is_none()
                && a.stop.is_cancelled()
                && a.room.stop.is_cancelled()
                && a.mcp.is_none()
        );
        anyhow::ensure!(
            a.portal.session()?.is_empty(),
            "cookie persisted after sign out"
        );
        Ok(())
    })??;
    cx.background_executor()
        .timer(std::time::Duration::from_millis(200))
        .await;
    handle.update(cx, |g, _, _| {
        assert!(g.desktop.is_none());
        g.register = true;
    })?;
    submit(cx, "local_fixture")?;
    wait_auth(handle, cx).await?;
    let (accounts, session, second) = handle.update(cx, |g, _, _| -> anyhow::Result<_> {
        let second = g
            .desktop
            .clone()
            .ok_or_else(|| anyhow::anyhow!("registration failed"))?;
        Ok((
            g.capture_accounts(),
            g.portal.as_ref().unwrap().session()?,
            second,
        ))
    })??;
    // Revoke only on the local server. The WebView still has the old cookie.
    accounts.logout(&session).await?;
    handle.update(cx, |gate, w, cx| gate.poll(w, cx, true))?;
    wait_auth(handle, cx).await?;
    handle.update(cx, |gate, _, cx| -> anyhow::Result<()> {
        anyhow::ensure!(gate.desktop.is_none() && second.read(cx).stop.is_cancelled());
        anyhow::ensure!(gate.portal.as_ref().unwrap().session()?.is_empty());
        Ok(())
    })??;
    Ok(())
}

#[cfg(feature = "capture")]
async fn browser_url(
    handle: gpui::WindowHandle<crate::auth::Gate>,
    cx: &mut gpui::AsyncApp,
) -> anyhow::Result<String> {
    let now = std::time::Instant::now();
    loop {
        let url = handle.update(cx, |g, _, _| {
            g.github.as_ref().and_then(|login| login.url.clone())
        })?;
        if let Some(url) = url {
            anyhow::ensure!(
                url.starts_with("http://127.0.0.1:"),
                "expected isolated test service"
            );
            return Ok(url);
        }
        anyhow::ensure!(now.elapsed().as_secs() < 5, "browser did not start");
        cx.background_executor()
            .timer(std::time::Duration::from_millis(25))
            .await;
    }
}

#[cfg(feature = "capture")]
async fn wait_auth(
    handle: gpui::WindowHandle<crate::auth::Gate>,
    cx: &mut gpui::AsyncApp,
) -> anyhow::Result<()> {
    let start = std::time::Instant::now();
    while handle.update(cx, |g, _, _| g.busy || g.github.is_some())? {
        anyhow::ensure!(start.elapsed().as_secs() < 6, "login timed out");
        cx.background_executor()
            .timer(std::time::Duration::from_millis(25))
            .await;
    }
    Ok(())
}

#[cfg(feature = "capture")]
pub fn size_capture(
    handle: gpui::WindowHandle<crate::auth::Gate>,
    cx: &mut gpui::AsyncApp,
    width: i32,
    height: i32,
) -> anyhow::Result<()> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_SIZE};
    let (hwnd, scale) = handle.update(cx, |_, w, _| -> anyhow::Result<_> {
        let RawWindowHandle::Win32(raw) = HasWindowHandle::window_handle(w)?.as_raw() else {
            anyhow::bail!("Windows capture only")
        };
        Ok((raw.hwnd.get(), w.scale_factor()))
    })??;
    let (x, y) = (
        (width as f32 * scale) as isize,
        (height as f32 * scale) as isize,
    );
    // SAFETY: synchronous size notification to our own hidden GPUI surface on
    // its UI thread, outside of an App borrow. No input, focus or visibility change.
    unsafe {
        SendMessageW(hwnd as _, WM_SIZE, 0, (y << 16) | x);
    }
    Ok(())
}
