//! Links native OS graphics and windowing libraries for `mizu` (`GTK3 + Cairo + Pango + FontConfig` on Linux).

fn main() {
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_OS");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        for lib in [
            "gtk-3",
            "gdk-3",
            "gdk_pixbuf-2.0",
            "cairo",
            "pango-1.0",
            "pangocairo-1.0",
            "gobject-2.0",
            "glib-2.0",
            "fontconfig",
        ] {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
}
