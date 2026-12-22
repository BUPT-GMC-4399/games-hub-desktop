use super::{Button, DARK, PRIMARY, col, hint, icon, row, title};
use crate::auth::Gate;
use crate::input::TextInput;
use gpui::{
    Context, Div, Entity, Focusable, KeyDownEvent, Render, Role, Window, div, img, prelude::*, px,
    rgb,
};

type Cx<'a> = Context<'a, Gate>;

fn button(
    label: &'static str,
    action: impl Fn(&mut Gate, &mut Window, &mut Cx) + 'static,
    cx: &Cx,
) -> Button {
    row()
        .id(label)
        .role(Role::Button)
        .aria_label(label)
        .focusable()
        .tab_index(0)
        .justify_center()
        .gap_2()
        .h(px(42.))
        .px(px(12.))
        .rounded(px(8.))
        .cursor_pointer()
        .focus_visible(|s| s.border_2().border_color(rgb(DARK.accent)))
        .on_click(cx.listener(move |gate, _, w, cx| action(gate, w, cx)))
}

fn field(label: &'static str, input: &Entity<TextInput>, w: &Window, cx: &Cx) -> Div {
    col().gap_2().child(title(label, 14.)).child(
        row()
            .h(px(44.))
            .rounded(px(8.))
            .px(px(12.))
            .bg(rgb(DARK.raised))
            .border_1()
            .border_color(rgb(if input.focus_handle(cx).is_focused(w) {
                DARK.accent
            } else {
                DARK.line
            }))
            .child(input.clone()),
    )
}

impl Gate {
    fn form(&self, w: &Window, cx: &Cx) -> Div {
        let heading = if self.register {
            "创建 Games Hub 账号"
        } else {
            "登录 Games Hub"
        };
        let submit = if self.register {
            "注册并登录"
        } else {
            "登录"
        };
        let other = if self.register {
            "返回登录"
        } else {
            "注册账号"
        };
        let compact = w.viewport_size().height < px(730.) && (self.retry || self.error.is_some());
        let mut form = col()
            .w(px(360.))
            .gap(px(if compact { 13. } else { 18. }))
            .child(
                col()
                    .items_center()
                    .gap(px(14.))
                    .mb(px(7.))
                    .child(img(self.logo.clone()).size(px(if compact { 42. } else { 64. })))
                    .child(title(heading, 26.)),
            );
        if self.busy {
            return form.child(row().justify_center().child(DARK.muted("正在验证账号…")));
        }
        if self.portal.is_some() {
            form = form
                .child(field("用户名", &self.username, w, cx))
                .when(self.register, |f| {
                    f.child(
                        DARK.muted("3–24 位英文字母、数字、下划线或连字符")
                            .mt(px(-12.)),
                    )
                })
                .child(field("密码", &self.password, w, cx))
                .when(self.register, |f| {
                    f.child(DARK.muted("密码长度为 6–128 字节").mt(px(-12.)))
                });
        }
        if let Some(e) = &self.error {
            form = form.child(hint(e.clone(), DARK.error));
        }
        if self.retry {
            form = form.child(
                button("重试", Gate::resume, cx)
                    .bg(rgb(DARK.raised))
                    .hover(|s| s.bg(rgb(DARK.hover)))
                    .child("重试"),
            );
        }
        if self.portal.is_none() {
            return form;
        }
        let rule = || div().flex_1().h(px(1.)).bg(rgb(DARK.line));
        form.child(
            button(submit, Gate::submit, cx)
                .bg(rgb(PRIMARY))
                .hover(|s| s.bg(rgb(0x695ae4)))
                .text_color(rgb(0xffffff))
                .child(title(submit, 15.)),
        )
        .child(
            row()
                .gap(px(12.))
                .child(rule())
                .child(DARK.muted("或"))
                .child(rule()),
        )
        .child(
            button("使用 GitHub 继续", |a, w, cx| a.github(w, cx), cx)
                .bg(rgb(DARK.raised))
                .border_1()
                .border_color(rgb(DARK.line))
                .hover(|s| s.bg(rgb(DARK.hover)))
                .child(icon("git", 18., DARK.ink))
                .child("使用 GitHub 继续")
                .child(icon("external", 15., DARK.sub)),
        )
        .child(
            row()
                .justify_center()
                .child(DARK.muted(if self.register {
                    "已有账号？"
                } else {
                    "还没有账号？"
                }))
                .child(
                    button(
                        other,
                        |a, w, cx| {
                            if a.busy {
                                return;
                            }
                            a.password.update(cx, |i, cx| i.reset(w, cx));
                            a.register = !a.register;
                            a.error = None;
                            cx.notify();
                        },
                        cx,
                    )
                    .px(px(5.))
                    .text_color(rgb(DARK.accent))
                    .hover(|s| s.underline())
                    .child(other),
                ),
        )
    }
}
impl Render for Gate {
    fn render(&mut self, w: &mut Window, cx: &mut Cx) -> impl IntoElement {
        if let Some(desktop) = &self.desktop {
            return div().size_full().child(desktop.clone());
        }
        let base = col()
            .size_full()
            .bg(rgb(DARK.side))
            .text_color(rgb(DARK.ink))
            .font_family("Microsoft YaHei UI")
            .text_size(px(14.))
            .on_key_down(cx.listener(
                |a, e: &KeyDownEvent, w, cx| match e.keystroke.key.as_str() {
                    "enter"
                        if a.username.focus_handle(cx).is_focused(w)
                            || a.password.focus_handle(cx).is_focused(w) =>
                    {
                        a.submit(w, cx)
                    }
                    "escape" if a.github.is_some() => a.cancel_github(cx),
                    "tab" if e.keystroke.modifiers.shift => w.focus_prev(cx),
                    "tab" => w.focus_next(cx),
                    _ => (),
                },
            ));
        if let Some(pending) = &self.github {
            let ready = pending.url.is_some();
            return base.items_center().justify_center().child(
                col()
                    .w(px(380.))
                    .items_center()
                    .gap(px(18.))
                    .child(img(self.logo.clone()).size(px(64.)))
                    .child(title(
                        if ready {
                            "在浏览器中完成授权"
                        } else {
                            "正在连接 Games Hub…"
                        },
                        24.,
                    ))
                    .when(ready, |form| {
                        form.child(
                            DARK.muted("请在默认浏览器中确认 GitHub 账号，授权后将自动登录。"),
                        )
                        .child(
                            button("重新打开浏览器", |g, _, cx| g.reopen(cx), cx)
                                .bg(rgb(PRIMARY))
                                .text_color(rgb(0xffffff))
                                .hover(|s| s.bg(rgb(0x695ae4)))
                                .w_full()
                                .child(icon("external", 17., 0xffffff))
                                .child("重新打开浏览器"),
                        )
                    })
                    .child(
                        button("取消授权", |g, _, cx| g.cancel_github(cx), cx)
                            .text_color(rgb(DARK.accent))
                            .hover(|s| s.underline())
                            .child("取消授权"),
                    ),
            );
        }
        // Keep the form readable on compact windows, with game controls on the margins.
        let mut wall = base
            .relative()
            .overflow_hidden()
            .items_center()
            .justify_center();
        let s = w.viewport_size();
        let span = (f32::from(s.width) - 410.) / 2.;
        for (name, x, y, scale) in [
            ("game", 0.49, 0.22, 0.32),
            ("hash", 0.15, 0.48, 0.19),
            ("headset", 0.62, 0.69, 0.24),
            ("play", 0.23, 0.89, 0.13),
            ("studio", 0.72, 0.16, 0.21),
            ("chat", 0.32, 0.39, 0.23),
            ("star", 0.80, 0.60, 0.15),
            ("game", 0.42, 0.81, 0.34),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, x, y, sz))| {
            (
                name,
                if i < 4 {
                    x * span
                } else {
                    f32::from(s.width) - span + x * span
                },
                y,
                sz,
            )
        }) {
            let d = (span * scale).min(170.);
            wall = wall.child(
                div()
                    .absolute()
                    .left(px(x - d / 2.))
                    .top(px(f32::from(s.height) * y - d / 2.))
                    .child(icon(name, d, 0x282a3c)),
            );
        }
        wall.child(self.form(w, cx))
    }
}
