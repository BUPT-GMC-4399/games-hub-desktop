//! Native builds and user preferences. Only Build travels over the wire.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Child, Command},
};
use tempfile::NamedTempFile;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};

use crate::room::Server;

const MAX_BYTES: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Build {
    pub title: String,
    pub version: String,
    pub hash: String,
    pub bytes: u64,
}

impl Build {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.hash.len() == 64 && self.hash.bytes().all(|v| v.is_ascii_hexdigit()),
            "无效的 SHA-256"
        );
        ensure!(
            (88..=MAX_BYTES).contains(&self.bytes),
            "单个 EXE 限制为 8 GiB"
        );
        ensure!(
            valid_label(&self.title, 80) && valid_label(&self.version, 32),
            "请检查游戏名称和版本"
        );
        Ok(())
    }

    pub fn inspect(path: &Path, title: String, version: String) -> Result<Self> {
        ensure!(
            path.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("exe")),
            "请选择独立 EXE"
        );
        let mut f = locked_file(path)?;
        let bytes = f.metadata()?.len();
        ensure!(bytes <= MAX_BYTES, "单个 EXE 限制为 8 GiB");
        check_pe(&mut f)?;
        let mut h = Sha256::new();
        std::io::copy(&mut f, &mut h)?;
        let result = Self {
            title,
            version,
            hash: hex::encode(h.finalize()),
            bytes,
        };
        result.validate()?;
        Ok(result)
    }
}

pub fn valid_label(text: &str, max: usize) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= max
        && !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

fn locked_file(path: &Path) -> Result<File> {
    let file = File::options()
        .read(true)
        .share_mode(1)
        .open(path)
        .context("无法打开文件，请检查路径和占用情况")?;
    ensure!(file.metadata()?.is_file(), "不是普通文件");
    Ok(file)
}

fn check_pe(f: &mut File) -> Result<()> {
    let mut dos = [0; 64];
    f.read_exact(&mut dos)?;
    ensure!(dos.starts_with(b"MZ"), "缺少 MZ 文件头");
    let offset = u32::from_le_bytes(dos[60..].try_into()?);
    ensure!(offset >= 64, "PE 文件头无效");
    f.seek(SeekFrom::Start(offset.into()))?;
    let mut pe = [0; 24];
    f.read_exact(&mut pe)?;
    let flags = u16::from_le_bytes([pe[22], pe[23]]);
    ensure!(
        pe.starts_with(b"PE\0\0") && flags & 0x2002 == 2,
        "需要 Windows 可执行文件，不能是 DLL"
    );
    f.rewind()?;
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Installed {
    pub build: Build,
    pub path: PathBuf,
    pub source: String,
}
impl Installed {
    pub fn verified_file(&self, path: &Path) -> Result<File> {
        ensure!(
            path.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("exe")),
            "无效入口"
        );
        // Deny writes and replacement until Windows has mapped the image.
        let mut file = locked_file(path)?;
        check_pe(&mut file)?;
        let mut digest = Sha256::new();
        std::io::copy(&mut file, &mut digest)?;
        ensure!(
            hex::encode(digest.finalize()) == self.build.hash,
            "文件已变化，请重新导入"
        );
        file.rewind()?;
        Ok(file)
    }
    pub fn launch(
        &self,
        stop: &tokio_util::sync::CancellationToken,
        link: &crate::spatial::Link,
    ) -> Result<Child> {
        let path = self.path.canonicalize()?;
        let _lock = self.verified_file(&path)?;
        ensure!(!stop.is_cancelled(), "登录已结束");
        let child = Command::new(&path)
            .env("GAMES_HUB_PORT", link.port.to_string())
            .env("GAMES_HUB_TOKEN", link.token.to_string())
            .current_dir(path.parent().context("无法定位游戏目录")?)
            .spawn()?;
        Ok(child)
    }
}

pub async fn receive(
    mut input: impl AsyncRead + Unpin,
    dir: &Path,
    build: Build,
    source: String,
    mut progress: impl FnMut(u64),
) -> Result<Installed> {
    build.validate()?;
    fs::create_dir_all(dir)?;
    let dest = dir.join(format!("{}.exe", build.hash));
    let mut temp = NamedTempFile::new_in(dir)?;
    let mut out = tokio::fs::File::from_std(temp.as_file().try_clone()?);
    let mut buf = vec![0; 128 * 1024];
    let mut total = 0;
    let mut sha = Sha256::new();
    loop {
        let n = input.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        total += n as u64;
        ensure!(total <= build.bytes, "对方发送的数据超过声明的大小");
        sha.update(&buf[..n]);
        out.write_all(&buf[..n]).await?;
        progress(total);
    }
    ensure!(
        total == build.bytes && hex::encode(sha.finalize()) == build.hash,
        "下载不完整或文件校验失败"
    );
    out.flush().await?;
    drop(out);
    temp.as_file_mut().rewind()?;
    check_pe(temp.as_file_mut())?;
    let mut zone = temp.path().as_os_str().to_owned();
    zone.push(":Zone.Identifier");
    fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")
        .context("下载目录需要支持 Windows 来源标记")?;
    match temp.persist_noclobber(&dest) {
        Ok(_) => {}
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
            let old = Build::inspect(&dest, build.title.clone(), build.version.clone())?;
            ensure!(old == build, "同名文件已变化，未覆盖");
        }
        Err(e) => return Err(e.into()),
    }
    Ok(Installed {
        path: dest,
        build,
        source,
    })
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub light: bool,
    pub games: Vec<Installed>,
    pub stars: BTreeSet<String>,
    pub recent: Vec<String>,
    pub minutes: BTreeMap<String, u64>,
    pub servers: Vec<Server>,
    pub flat_audio: bool,
    pub download_dir: Option<PathBuf>,
}

impl Preferences {
    pub fn read(root: &Path) -> Result<Self> {
        let path = root.join("library.json");
        let mut prefs: Self = if path.try_exists()? {
            serde_json::from_reader(File::open(path)?)?
        } else {
            Self::default()
        };
        if prefs.servers.is_empty() {
            prefs.servers.push(Server::new("GMC 游研社".into()));
        }
        for g in &prefs.games {
            g.build.validate()?;
        }
        ensure!(
            prefs.servers.iter().all(|s| !s.text.is_empty()),
            "服务器配置缺少文字频道"
        );
        Ok(prefs)
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        let mut tmp = NamedTempFile::new_in(root)?;
        serde_json::to_writer_pretty(&mut tmp, self)?;
        tmp.flush()?;
        tmp.persist(root.join("library.json"))?;
        Ok(())
    }
    pub fn install(&mut self, game: Installed) {
        self.games
            .retain(|g| g.build.hash != game.build.hash && g.path != game.path);
        self.games.insert(0, game);
    }
    pub fn record(&mut self, id: String) {
        self.recent.retain(|s| s != &id);
        self.recent.insert(0, id);
        self.recent.truncate(100);
    }
}

#[cfg(test)]
pub fn sample(dir: &Path) -> Installed {
    let mut data = vec![0; 65536];
    data[..2].copy_from_slice(b"MZ");
    data[60] = 64;
    data[64..66].copy_from_slice(b"PE");
    data[86] = 2;
    let path = dir.join("fixture.exe");
    fs::write(&path, data).unwrap();
    Installed {
        build: Build::inspect(&path, "Fixture".into(), "0.1".into()).unwrap(),
        path,
        source: "test".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn validates_executable_and_digest_before_commit() {
        let dir = tempfile::tempdir().unwrap();
        let mut f = sample(dir.path());
        let bytes = fs::read(&f.path).unwrap();
        let target = dir.path().join("out");
        let installed = receive(
            bytes.as_slice(),
            &target,
            f.build.clone(),
            "test".into(),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(fs::read(installed.path).unwrap(), bytes);
        f.build.hash = "0".repeat(64);
        assert!(
            receive(
                bytes.as_slice(),
                &target,
                f.build.clone(),
                "test".into(),
                |_| {}
            )
            .await
            .is_err()
        );
        f.build.hash = "../x".into();
        assert!(f.build.validate().is_err());
        assert_eq!(fs::read_dir(target).unwrap().count(), 1);
        fs::write(&f.path, b"not a program").unwrap();
        assert!(Build::inspect(&f.path, "X".into(), "1".into()).is_err());
    }
    #[test]
    fn preferences_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Preferences::read(dir.path()).unwrap();
        p.save(dir.path()).unwrap();
        p.record("a".into());
        p.record("b".into());
        p.record("a".into());
        p.install(sample(dir.path()));
        p.save(dir.path()).unwrap();
        let read = Preferences::read(dir.path()).unwrap();
        assert_eq!(read.recent, ["a", "b"]);
        assert_eq!(read.games.len(), 1);
        assert_eq!(read.servers.len(), 1);
    }
}
