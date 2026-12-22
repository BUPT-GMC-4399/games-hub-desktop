use resvg::{tiny_skia, usvg};
use std::path::PathBuf;
fn main() {
    println!("cargo:rerun-if-changed=assets/mark.svg");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo output directory"));
    let tree = usvg::Tree::from_data(include_bytes!("assets/mark.svg"), &usvg::Options::default())
        .expect("valid brand artwork");
    let mut icon = ico::IconDir::new(ico::ResourceType::Icon);
    for size in [16, 24, 32, 48, 64, 128, 256] {
        let mut pixels = tiny_skia::Pixmap::new(size, size).expect("valid icon size");
        let s = size as f32 / 256.;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(s, s),
            &mut pixels.as_mut(),
        );
        let png = pixels.encode_png().expect("encode mark");
        if size == 128 {
            std::fs::write(out.join("mark.png"), &png).expect("write mark");
        }
        let image = ico::IconImage::read_png(std::io::Cursor::new(png)).expect("decode icon");
        icon.add_entry(ico::IconDirEntry::encode(&image).expect("icon entry"));
    }
    let path = out.join("hub.ico");
    icon.write(std::fs::File::create(&path).expect("create icon"))
        .expect("write icon");
    winres::WindowsResource::new()
        .set_icon(&path.to_string_lossy())
        .set("ProductName", "Games Hub")
        .set("FileDescription", "Games Hub Desktop")
        .compile()
        .expect("Windows application resources");
}
