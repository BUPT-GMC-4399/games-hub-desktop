use super::library::size_text;
use super::{Action, Cx, Desktop, Page, Theme, avatar, btn, col, fill, icon, primary, row, title};
use gpui::{Div, Window, div, prelude::*, px, rgb};

fn section(name: impl Into<gpui::SharedString>) -> Div {
    title(name, 17.).mt(px(14.)).mb(px(2.)).flex_none()
}
impl Theme {
    fn setting(
        self,
        label: &'static str,
        value: impl Into<gpui::SharedString>,
        button: impl IntoElement,
    ) -> Div {
        row()
            .gap(px(14.))
            .w_full()
            .flex_none()
            .py(px(12.))
            .border_b_1()
            .border_color(rgb(self.line))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(5.))
                    .child(title(label, 15.))
                    .child(self.muted(value).truncate()),
            )
            .child(button)
    }
}
impl Desktop {
    pub(super) fn chat(&self, w: &Window, cx: &Cx) -> Div {
        let t = self.theme();
        let state = self.room.state.read();
        let mut log = col()
            .id("messages")
            .overflow_y_scroll()
            .track_scroll(&self.chat_scroll)
            .flex_1()
            .p(px(24.))
            .gap(px(20.));
        log = log.child(
            col()
                .flex_none()
                .gap(px(7.))
                .child(icon("chat", 38., t.accent))
                .child(title(self.channel.clone(), 22.))
                .child(t.muted(if self.channel == "Bug 反馈" {
                    "请说明游戏版本、复现步骤、预期与实际结果。"
                } else {
                    "消息只在本服务器内共享，房主保留最近 100 条。"
                })),
        );
        for msg in state
            .server
            .history
            .iter()
            .filter(|m| m.channel == self.channel)
        {
            let clock = msg.time % 86400;
            log = log.child(
                row()
                    .gap(px(12.))
                    .items_start()
                    .flex_none()
                    .child(avatar(&msg.author, 36.))
                    .child(
                        col()
                            .min_w_0()
                            .flex_1()
                            .gap(px(5.))
                            .child(
                                row()
                                    .gap(px(10.))
                                    .child(
                                        title(msg.author.clone(), 14.)
                                            .truncate()
                                            .text_color(rgb(t.accent)),
                                    )
                                    .child(t.muted(format!(
                                        "{:02}:{:02} UTC",
                                        clock / 3600,
                                        clock % 3600 / 60
                                    ))),
                            )
                            .child(div().line_height(px(22.)).child(msg.text.clone())),
                    ),
            );
        }
        let mut people = col()
            .id("members")
            .w(px(188.))
            .p(px(16.))
            .gap(px(14.))
            .h_full()
            .bg(rgb(t.side))
            .overflow_y_scroll()
            .child(title(format!("在线成员 · {}", state.members.len()), 14.));
        for (&id, m) in &state.members {
            people = people.child(
                row().gap(px(9.)).child(avatar(&m.name, 32.)).child(
                    col()
                        .min_w_0()
                        .child(div().truncate().child(m.name.clone()))
                        .child(
                            t.muted(m.voice.clone().unwrap_or_else(|| {
                                if id == 0 {
                                    "房主".into()
                                } else {
                                    "在线".into()
                                }
                            }))
                            .truncate(),
                        ),
                ),
            );
        }
        row()
            .flex_1()
            .min_h_0()
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(
                        row()
                            .px(px(24.))
                            .h(px(56.))
                            .flex_none()
                            .gap_2()
                            .border_b_1()
                            .border_color(rgb(t.line))
                            .child(icon("hash", 20., t.sub))
                            .child(title(self.channel.clone(), 16.).truncate())
                            .child(fill())
                            .when(self.room.id == 0, |b| {
                                b.child(t.button("邀请队友加入", Action::Invite, cx))
                            })
                            .child(t.small("x", "关闭文字频道", Action::Show(Page::Library), cx)),
                    )
                    .child(log)
                    .child(
                        row()
                            .p(px(18.))
                            .gap(px(10.))
                            .child(t.input(&self.composer, w, cx))
                            .child(
                                primary("发送", Action::Post, cx)
                                    .child(icon("send", 16., 0xffffff)),
                            ),
                    ),
            )
            .when(w.viewport_size().width > px(1080.), |r| r.child(people))
    }
    fn settings(&self, _w: &Window, cx: &Cx) -> Div {
        let t = self.theme();
        let directory = self
            .prefs
            .download_dir
            .clone()
            .unwrap_or_else(|| self.root.join("Games"));
        let mut body = col()
            .gap(px(5.))
            .flex_none()
            .child(section("账户与外观"))
            .child(
                t.setting(
                    "Games Hub",
                    self.account.display_name.clone(),
                    row()
                        .gap_2()
                        .child(t.button("退出登录", Action::Logout, cx))
                        .child(primary("账户管理", Action::Web("/settings".into()), cx)),
                ),
            )
            .child(t.setting(
                "主题",
                "即时切换客户端的深浅配色",
                t.button(
                    if self.prefs.light {
                        "切换至深色"
                    } else {
                        "切换至浅色"
                    },
                    Action::Theme,
                    cx,
                ),
            ))
            .child(section("游戏与语音"))
            .child(t.setting(
                "下载目录",
                if self.prefs.download_dir.is_some() {
                    directory.to_string_lossy().to_string()
                } else {
                    r"%LOCALAPPDATA%\GamesHubDesktop\Games".into()
                },
                t.button("更改目录", Action::ChooseDir, cx),
            ))
            .child(t.setting(
                "空间语音",
                "使用 Windows 默认设备。游戏提供坐标后，按距离与朝向混音。",
                t.button(
                    if self.prefs.flat_audio {
                        "开启空间音频"
                    } else {
                        "关闭空间音频"
                    },
                    Action::Spatial,
                    cx,
                ),
            ))
            .child(section("开发者集成"))
            .child(t.setting(
                "本机 MCP 与位置接口",
                "允许持有令牌的本机工具查询游戏库、频道和版本，或更新玩家位置。",
                t.button(
                    if self.mcp.is_some() {
                        "停止服务"
                    } else {
                        "开启服务"
                    },
                    Action::ToggleLink,
                    cx,
                ),
            ));
        if let Some(link) = &self.mcp {
            body = body.child(t.setting(
                "Streamable HTTP",
                format!("http://127.0.0.1:{}/mcp   ·   POST /position", link.port),
                t.button("复制访问令牌", Action::CopyKey, cx),
            ));
        }
        body.child(
            t.muted(format!(
                "Games Hub Desktop    v{}    ·    Rust / Poem / GPUI",
                env!("CARGO_PKG_VERSION")
            ))
            .mt(px(18.)),
        )
    }
    fn lobby(&self, w: &Window, cx: &Cx) -> Div {
        let t = self.theme();
        let s = self.room.state.read();
        let host = self.room.id == 0;
        let mut body = col()
            .flex_none()
            .gap(px(14.))
            .child(
                row()
                    .gap(px(10.))
                    .child(icon("users", 24., t.accent))
                    .child(title(s.server.name.clone(), 20.).truncate())
                    .child(fill())
                    .when(host, |b| {
                        b.child(primary(
                            if self.room.hosting() {
                                "复制邀请码"
                            } else {
                                "开启联机并邀请"
                            },
                            Action::Invite,
                            cx,
                        ))
                    })
                    .when(!host || self.room.hosting(), |b| {
                        b.child(t.button(
                            if host {
                                "结束联机"
                            } else {
                                "离开服务器"
                            },
                            Action::Leave,
                            cx,
                        ))
                    }),
            )
            .child(t.muted(
                "房主在线时，受邀成员可加入频道、分享构建并传输游戏数据。请仅与信任的人共享邀请。",
            ))
            .child(
                row()
                    .gap(px(12.))
                    .flex_wrap()
                    .children(s.members.iter().map(|(&id, m)| {
                        row()
                            .gap(px(7.))
                            .child(avatar(&m.name, 30.))
                            .child(m.name.clone())
                            .child(t.muted(if id == 0 {
                                "房主"
                            } else if id == self.room.id {
                                "我"
                            } else {
                                "成员"
                            }))
                    })),
            )
            .child(section("语音房间"))
            .child(
                row()
                    .gap(px(12.))
                    .flex_wrap()
                    .children(s.server.voice.iter().map(|name| {
                        let joined = self.room.local_voice(&s).as_ref() == Some(name);
                        btn(
                            format!("room-{name}"),
                            format!(
                                "{} · {name}",
                                if joined {
                                    "退出语音"
                                } else {
                                    "加入语音"
                                }
                            ),
                            if joined {
                                Action::LeaveVoice
                            } else {
                                Action::Voice(name.clone())
                            },
                            cx,
                        )
                        .bg(rgb(if joined { t.selected } else { t.raised }))
                        .hover(move |b| b.bg(rgb(t.hover)))
                        .child(icon("voice", 18., if joined { t.green } else { t.sub }))
                        .child(format!(
                            "{}  ·  {}",
                            name,
                            if joined { "退出语音" } else { "加入" }
                        ))
                    })),
            )
            .child(t.muted("点击加入会启用麦克风。从客户端启动的适配游戏可自动同步角色位置。"))
            .child(section("UDP 游戏联机"));
        let port = self.room.tunnel.lock().as_ref().map(|t| t.port);
        body = if let Some(port) = port {
            body.child(
                row()
                    .gap_3()
                    .child(t.muted(format!(
                        "{} 127.0.0.1:{port}",
                        if host {
                            "转发到本机游戏"
                        } else {
                            "请在游戏中连接"
                        }
                    )))
                    .child(t.button("停止转发", Action::Bridge, cx)),
            )
        } else {
            body.child(t.muted(if host {
                "输入本机游戏服务器监听的 UDP 端口。开启后，房间成员可以向该端口发包。"
            } else {
                "输入本机空闲 UDP 端口。开启后，在游戏里连接 127.0.0.1 和此端口。"
            }))
            .child(
                row()
                    .gap_2()
                    .child(title("UDP 端口", 14.))
                    .child(t.input(&self.field, w, cx))
                    .child(t.button("开启转发", Action::Bridge, cx)),
            )
        };
        body = body
            .child(section("房间共享的游戏"))
            .child(t.muted("在创作中心发布 Windows 构建。下载后请核对来源和文件指纹。"));
        for (&id, m) in &s.members {
            for b in &m.builds {
                let have = self.prefs.games.iter().any(|g| g.build.hash == b.hash);
                let action = if have {
                    Action::Play(b.hash.clone())
                } else {
                    Action::Fetch(id, b.hash.clone())
                };
                body = body.child(
                    row()
                        .gap_3()
                        .child(icon("game", 22., t.accent))
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    title(format!("{}   v{}", b.title, b.version), 15.).truncate(),
                                )
                                .child(
                                    t.muted(format!(
                                        "{}  ·  {}  ·  SHA-256  {}",
                                        m.name,
                                        size_text(b.bytes),
                                        b.hash.chars().take(16).collect::<String>()
                                    ))
                                    .truncate(),
                                ),
                        )
                        .child(
                            btn(format!("fetch-{id}-{}", b.hash), "获取版本", action, cx)
                                .bg(rgb(t.raised))
                                .hover(move |s| s.bg(rgb(t.hover)))
                                .child(if have {
                                    "已安装 · 启动"
                                } else {
                                    "P2P 下载"
                                }),
                        ),
                );
            }
        }
        body
    }
    fn studio(&self, w: &Window, cx: &Cx) -> Div {
        let t = self.theme();
        let mut body = col()
            .flex_none()
            .gap(px(14.))
            .child(section("Windows 构建"))
            .child(
                t.muted("选择独立 EXE 并填写版本号。导入后可上传站点草稿（80 MiB 内），也可仅分享给房间成员。"),
            )
            .child(
                row()
                    .gap_3()
                    .child(title("构建版本", 14.))
                    .child(t.input(&self.version, w, cx))
                    .child(primary("导入 EXE", Action::Import, cx)),
            );
        for g in &self.prefs.games {
            let b = &g.build;
            let sharing = self.room.sharing(&b.hash);
            body = body.child(
                row()
                    .gap_2()
                    .py(px(10.))
                    .border_b_1()
                    .border_color(rgb(t.line))
                    .child(icon("game", 22., t.accent))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(title(format!("{}  ·  v{}", b.title, b.version), 15.).truncate())
                            .child(
                                t.muted(format!("{}  ·  {}", size_text(b.bytes), &b.hash[..12]))
                                    .truncate(),
                            ),
                    )
                    .child(
                        btn(
                            format!("draft-{}", b.hash),
                            "上传到 Games Hub，默认仅作者可见",
                            Action::UploadDraft(b.hash.clone()),
                            cx,
                        )
                        .bg(rgb(t.raised))
                        .hover(move |s| s.bg(rgb(t.hover)))
                        .child("上传草稿"),
                    )
                    .child(
                        btn(
                            format!("share-{}", b.hash),
                            "发布或下架",
                            Action::Share(b.hash.clone()),
                            cx,
                        )
                        .bg(rgb(t.raised))
                        .hover(move |s| s.bg(rgb(t.hover)))
                        .child(icon("upload", 16., t.accent))
                        .child(if sharing {
                            "停止分享"
                        } else {
                            "发布至房间"
                        }),
                    )
                    .child(
                        btn(
                            format!("remove-{}", b.hash),
                            "从库移除",
                            Action::Remove(b.hash.clone()),
                            cx,
                        )
                        .hover(move |s| s.bg(rgb(t.hover)))
                        .child("移除"),
                    ),
            );
        }
        body = body
            .child(section("Games Hub 作品"))
            .child(t.muted(
                "上传 HTML、ZIP 或 EXE，管理草稿、发布版本和 GitHub Release，在看板中查看玩家反馈。",
            ))
            .child(
                row()
                    .gap_3()
                    .child(primary(
                        "上传游戏",
                        Action::Web("/manage/games/new".into()),
                        cx,
                    ))
                    .child(t.button("作品与反馈看板", Action::Web("/dashboard".into()), cx)),
            );
        if self.account.is_admin {
            body = body.child(section("站点管理")).child(row().child(t.button(
                "用户权限与 GitHub 设置",
                Action::Web("/admin".into()),
                cx,
            )));
        }
        body
    }
    pub(super) fn panel(&self, w: &Window, cx: &Cx) -> Div {
        let t = self.theme();
        let mut form = col().flex_none().gap(px(16.));
        let (heading, content) = match self.page {
            Page::Settings => ("设置", self.settings(w, cx)),
            Page::Studio => ("创作中心", self.studio(w, cx)),
            Page::Lobby => ("联机大厅", self.lobby(w, cx)),
            Page::AddServer => (
                "创建或加入服务器",
                form.child(t.muted(
                    "输入服务器名称创建社区，或粘贴队友的 gh1 邀请码。切换服务器将结束当前联机。",
                ))
                .child(row().child(t.input(&self.field, w, cx)))
                .child(
                    row()
                        .gap_3()
                        .child(primary("创建服务器", Action::Create, cx))
                        .child(t.button("使用邀请码加入", Action::Join, cx)),
                ),
            ),
            Page::AddChannel(voice) => (
                if voice {
                    "创建语音频道"
                } else {
                    "创建文字频道"
                },
                form.child(t.muted("输入频道名称，最多 24 字。"))
                    .child(row().child(t.input(&self.field, w, cx)))
                    .child(row().child(primary("创建频道", Action::Channel, cx))),
            ),
            Page::Confirm => {
                if let Some(g) = &self.pending {
                    let state = self.room.state.read();
                    let active = self.room.local_voice(&state);
                    let mut voice = row().gap_3().flex_wrap();
                    for name in &state.server.voice {
                        voice = voice.child(
                            btn(
                                format!("launch-voice-{name}"),
                                format!(
                                    "{} · {name}",
                                    if active.as_ref() == Some(name) {
                                        "退出语音"
                                    } else {
                                        "加入语音"
                                    }
                                ),
                                if active.as_ref() == Some(name) {
                                    Action::LeaveVoice
                                } else {
                                    Action::Voice(name.clone())
                                },
                                cx,
                            )
                            .bg(rgb(if Some(name) == active.as_ref() {
                                t.selected
                            } else {
                                t.raised
                            }))
                            .child(icon("mic", 16., t.accent))
                            .child(if Some(name) == active.as_ref() {
                                format!("退出语音 · {name}")
                            } else {
                                format!("加入 {name}")
                            }),
                        );
                    }
                    form=form.child(title(format!("{}   v{}",g.build.title,g.build.version),19.))
                        .child(t.muted("加入频道会启用麦克风。支持空间语音的游戏会同步角色坐标和朝向。"))
                        .child(voice)
                        .child(t.muted(format!("来源  ·  {}",g.source)))
                        .child(div().child(g.path.to_string_lossy().to_string()))
                        .child(t.muted(format!("SHA-256   {}",g.build.hash)))
                        .child(div().text_color(rgb(t.error)).child("此 EXE 将以你的 Windows 用户权限运行。请先通过可信渠道核对发布者和完整文件指纹。"))
                        .child(row().gap_3().child(primary("信任并运行",Action::Launch,cx)).child(t.button("取消",Action::Show(Page::Library),cx)));
                }
                ("确认启动", form)
            }
            Page::Feedback => {
                let local = self
                    .prefs
                    .games
                    .iter()
                    .find(|g| g.build.hash == self.featured);
                let name = local
                    .map(|g| g.build.title.clone())
                    .or_else(|| {
                        self.catalog
                            .games
                            .iter()
                            .find(|g| g.slug == self.featured)
                            .map(|g| g.title.clone())
                    })
                    .unwrap_or_default();
                form = form
                    .child(title(name, 18.))
                    .child(t.muted("描述问题、复现步骤和预期结果。"))
                    .child(row().child(t.input(&self.field, w, cx)));
                if local.is_none() {
                    form = form
                        .child(t.muted(
                            "反馈会连同截图发送至原站开发者看板，请先确认截图不含敏感信息。",
                        ))
                        .child(
                            row()
                                .gap_3()
                                .child(t.button("选择游戏截图", Action::Screenshot, cx))
                                .child(
                                    t.muted(
                                        self.png
                                            .as_ref()
                                            .and_then(|p| p.file_name())
                                            .map(|n| n.to_string_lossy().into_owned())
                                            .unwrap_or_else(|| "尚未选择".into()),
                                    ),
                                ),
                        );
                    form = form.child(row().child(primary("提交 Bug", Action::Submit, cx)));
                } else {
                    form = form
                        .child(t.muted("会附带构建版本与哈希前缀，当前服务器的所有成员可见。"))
                        .child(row().child(primary("发送到 Bug 反馈频道", Action::Submit, cx)));
                }
                ("反馈问题", form)
            }
            _ => ("", form),
        };
        div().flex().min_h_0().flex_1().child(
            col()
                .id(format!("panel-{heading}"))
                .w_full()
                .overflow_y_scroll()
                .p(px(30.))
                .gap(px(18.))
                .child(
                    row()
                        .flex_none()
                        .gap_3()
                        .child(t.small("back", "返回游戏库", Action::Show(Page::Library), cx))
                        .child(title(heading, 24.)),
                )
                .child(content),
        )
    }
}
