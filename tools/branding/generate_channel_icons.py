#!/usr/bin/env python3
"""Deterministic Seaow Music channel icon and logo generator.

Generates high-craft anti-aliased (4x supersampled) application icons for all three
release channels across Windows (.ico), Linux (hicolor PNGs), Android (adaptive
foreground/background/monochrome + legacy mipmaps), and Desktop/Web assets:

- release (Production): Espresso Dark  (#161210 bg, #372F2A rim, #F2B880 bars)
- beta    (Beta):       Crema Light    (#FFF8F4 bg, #D7C3B7 rim, #784922 bars)
- nightly (Nightly):    Cold Brew Mid. (#12141E bg, #2A314A rim, #9DB4FF bars)
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable

from PIL import Image, ImageDraw, ImageFont

REPO_ROOT = Path(__file__).resolve().parents[2]


@dataclass(frozen=True)
class ChannelBrand:
    slug: str
    android_flavor: str
    label: str
    subtitle: str
    bg_hex: str
    rim_hex: str
    bar_hex: str


CHANNELS: dict[str, ChannelBrand] = {
    "release": ChannelBrand(
        slug="release",
        android_flavor="main",
        label="Production",
        subtitle="Espresso Dark",
        bg_hex="#161210",
        rim_hex="#372F2A",
        bar_hex="#F2B880",
    ),
    "beta": ChannelBrand(
        slug="beta",
        android_flavor="beta",
        label="Beta",
        subtitle="Crema Light",
        bg_hex="#FFF8F4",
        rim_hex="#D7C3B7",
        bar_hex="#784922",
    ),
    "nightly": ChannelBrand(
        slug="nightly",
        android_flavor="nightly",
        label="Nightly",
        subtitle="Cold Brew Midnight",
        bg_hex="#12141E",
        rim_hex="#2A314A",
        bar_hex="#9DB4FF",
    ),
}

# Canonical 7-bar symmetrical acoustic waveform heights relative to badge diameter.
BAR_HEIGHT_RATIOS: tuple[float, ...] = (0.075, 0.28, 0.48, 0.68, 0.48, 0.28, 0.075)
BAR_WIDTH_RATIO: float = 0.076
BAR_GAP_RATIO: float = 0.036

ANDROID_DENSITIES: dict[str, tuple[int, int]] = {
    "mdpi": (48, 108),
    "hdpi": (72, 162),
    "xhdpi": (96, 216),
    "xxhdpi": (144, 324),
    "xxxhdpi": (192, 432),
}

ICO_SIZES: list[tuple[int, int]] = [
    (16, 16),
    (24, 24),
    (32, 32),
    (48, 48),
    (64, 64),
    (128, 128),
    (256, 256),
]

WINDOWS_SHELL_PNGS: dict[str, int] = {
    "32x32.png": 32,
    "64x64.png": 64,
    "128x128.png": 128,
    "128x128@2x.png": 256,
    "icon.png": 512,
    "StoreLogo.png": 50,
    "Square30x30Logo.png": 30,
    "Square44x44Logo.png": 44,
    "Square71x71Logo.png": 71,
    "Square89x89Logo.png": 89,
    "Square107x107Logo.png": 107,
    "Square142x142Logo.png": 142,
    "Square150x150Logo.png": 150,
    "Square284x284Logo.png": 284,
    "Square310x310Logo.png": 310,
}


def hex_to_rgba(hex_color: str, alpha: int = 255) -> tuple[int, int, int, int]:
    cleaned = hex_color.lstrip("#")
    return (
        int(cleaned[0:2], 16),
        int(cleaned[2:4], 16),
        int(cleaned[4:6], 16),
        alpha,
    )


def draw_waveform(
    draw: ImageDraw.ImageDraw,
    center_x: float,
    center_y: float,
    scale_diameter: float,
    color: tuple[int, int, int, int],
) -> None:
    count = len(BAR_HEIGHT_RATIOS)
    bar_w = scale_diameter * BAR_WIDTH_RATIO
    gap = scale_diameter * BAR_GAP_RATIO
    total_w = count * bar_w + (count - 1) * gap
    start_x = center_x - total_w / 2.0
    radius = bar_w / 2.0

    for idx, height_ratio in enumerate(BAR_HEIGHT_RATIOS):
        bar_h = max(bar_w, scale_diameter * height_ratio)
        x0 = start_x + idx * (bar_w + gap)
        x1 = x0 + bar_w
        y0 = center_y - bar_h / 2.0
        y1 = center_y + bar_h / 2.0
        draw.rounded_rectangle([x0, y0, x1, y1], radius=radius, fill=color)


def render_circular_badge(brand: ChannelBrand, size: int, margin_ratio: float = 0.04) -> Image.Image:
    ss = 4
    canvas_size = size * ss
    img = Image.new("RGBA", (canvas_size, canvas_size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)

    margin = canvas_size * margin_ratio
    diameter = canvas_size - 2.0 * margin
    rim_width = max(1, int(round(diameter * 0.022)))

    draw.ellipse(
        [margin, margin, canvas_size - margin, canvas_size - margin],
        fill=hex_to_rgba(brand.bg_hex),
        outline=hex_to_rgba(brand.rim_hex),
        width=rim_width,
    )
    draw_waveform(
        draw=draw,
        center_x=canvas_size / 2.0,
        center_y=canvas_size / 2.0,
        scale_diameter=diameter,
        color=hex_to_rgba(brand.bar_hex),
    )
    return img.resize((size, size), Image.Resampling.LANCZOS)


def render_adaptive_foreground(brand: ChannelBrand, size: int) -> Image.Image:
    """Renders 108dp Android adaptive foreground keeping bars inside the 66dp safe zone."""
    ss = 4
    canvas_size = size * ss
    img = Image.new("RGBA", (canvas_size, canvas_size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    safe_diameter = canvas_size * (62.0 / 108.0)
    draw_waveform(
        draw=draw,
        center_x=canvas_size / 2.0,
        center_y=canvas_size / 2.0,
        scale_diameter=safe_diameter,
        color=hex_to_rgba(brand.bar_hex),
    )
    return img.resize((size, size), Image.Resampling.LANCZOS)


def build_monochrome_vector_xml() -> str:
    """Builds a pure-vector 108x108 Android 13+ monochrome themed icon."""
    safe = 62.0
    count = len(BAR_HEIGHT_RATIOS)
    bar_w = safe * BAR_WIDTH_RATIO
    gap = safe * BAR_GAP_RATIO
    total_w = count * bar_w + (count - 1) * gap
    start_x = 54.0 - total_w / 2.0
    r = bar_w / 2.0

    paths: list[str] = []
    for idx, height_ratio in enumerate(BAR_HEIGHT_RATIOS):
        bar_h = max(bar_w, safe * height_ratio)
        x = start_x + idx * (bar_w + gap)
        y = 54.0 - bar_h / 2.0
        # Rounded rectangle path using cubic/arc-free quarter arcs
        x_r = x + r
        x_end = x + bar_w
        y_r = y + r
        y_end = y + bar_h
        y_end_r = y_end - r
        d = (
            f"M{x_r:.2f},{y:.2f} "
            f"A{r:.2f},{r:.2f} 0 0,1 {x_end:.2f},{y_r:.2f} "
            f"L{x_end:.2f},{y_end_r:.2f} "
            f"A{r:.2f},{r:.2f} 0 0,1 {x_r:.2f},{y_end:.2f} "
            f"A{r:.2f},{r:.2f} 0 0,1 {x:.2f},{y_end_r:.2f} "
            f"L{x:.2f},{y_r:.2f} "
            f"A{r:.2f},{r:.2f} 0 0,1 {x_r:.2f},{y:.2f}Z"
        )
        paths.append(f'    <path android:fillColor="#FFFFFF" android:pathData="{d}" />')

    body = "\n".join(paths)
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
        '    android:width="108dp"\n'
        '    android:height="108dp"\n'
        '    android:viewportWidth="108"\n'
        '    android:viewportHeight="108">\n'
        f"{body}\n"
        "</vector>\n"
    )


def save_ico(master_512: Image.Image, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    master_512.save(dest, format="ICO", sizes=ICO_SIZES)


def write_android_res(res_dir: Path, brand: ChannelBrand) -> None:
    values_dir = res_dir / "values"
    drawable_dir = res_dir / "drawable"
    anydpi_dir = res_dir / "mipmap-anydpi-v26"
    for d in (values_dir, drawable_dir, anydpi_dir):
        d.mkdir(parents=True, exist_ok=True)

    (values_dir / "ic_launcher_background.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        "<resources>\n"
        f'  <color name="ic_launcher_background">{brand.bg_hex}</color>\n'
        "</resources>\n",
        encoding="utf-8",
    )
    (drawable_dir / "ic_launcher_background.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
        '    android:width="108dp"\n'
        '    android:height="108dp"\n'
        '    android:viewportWidth="108"\n'
        '    android:viewportHeight="108">\n'
        "    <path\n"
        f'        android:fillColor="{brand.bg_hex}"\n'
        '        android:pathData="M0,0h108v108h-108z" />\n'
        "</vector>\n",
        encoding="utf-8",
    )
    (drawable_dir / "ic_launcher_monochrome.xml").write_text(
        build_monochrome_vector_xml(),
        encoding="utf-8",
    )
    adaptive_xml = (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
        '  <background android:drawable="@color/ic_launcher_background" />\n'
        '  <foreground android:drawable="@mipmap/ic_launcher_foreground" />\n'
        '  <monochrome android:drawable="@drawable/ic_launcher_monochrome" />\n'
        "</adaptive-icon>\n"
    )
    (anydpi_dir / "ic_launcher.xml").write_text(adaptive_xml, encoding="utf-8")
    (anydpi_dir / "ic_launcher_round.xml").write_text(adaptive_xml, encoding="utf-8")

    for density, (legacy_px, fg_px) in ANDROID_DENSITIES.items():
        mip_dir = res_dir / f"mipmap-{density}"
        mip_dir.mkdir(parents=True, exist_ok=True)
        badge = render_circular_badge(brand, legacy_px, margin_ratio=0.05)
        badge.save(mip_dir / "ic_launcher.png", format="PNG")
        badge.save(mip_dir / "ic_launcher_round.png", format="PNG")
        fg = render_adaptive_foreground(brand, fg_px)
        fg.save(mip_dir / "ic_launcher_foreground.png", format="PNG")


def generate_channel_assets(repo_root: Path) -> None:
    channels_root = repo_root / "apps" / "flutter" / "assets" / "icons" / "channels"
    for slug, brand in CHANNELS.items():
        ch_dir = channels_root / slug
        ch_dir.mkdir(parents=True, exist_ok=True)
        master = render_circular_badge(brand, 512)
        master.save(ch_dir / "icon.png", format="PNG")
        save_ico(master, ch_dir / "icon.ico")
        for filename, px in (
            ("32x32.png", 32),
            ("64x64.png", 64),
            ("128x128.png", 128),
            ("128x128@2x.png", 256),
            ("256x256.png", 256),
        ):
            render_circular_badge(brand, px).save(ch_dir / filename, format="PNG")

        # Android resources (both Flutter Android host and Native Android app)
        for app_rel in ("apps/flutter/android/app/src", "apps/android/app/src"):
            res_dir = repo_root / app_rel / brand.android_flavor / "res"
            write_android_res(res_dir, brand)

    # Sync Production (Espresso Dark) into default production slots
    prod = CHANNELS["release"]
    prod_master = render_circular_badge(prod, 512)
    flutter_icons = repo_root / "apps" / "flutter" / "assets" / "icons"
    prod_master.save(flutter_icons / "icon.png", format="PNG")
    save_ico(prod_master, flutter_icons / "icon.ico")
    save_ico(
        prod_master,
        repo_root / "apps" / "flutter" / "windows" / "runner" / "resources" / "app_icon.ico",
    )

    shell_icons = repo_root / "apps" / "desktop" / "shell" / "icons"
    if shell_icons.is_dir():
        save_ico(prod_master, shell_icons / "icon.ico")
        for filename, px in WINDOWS_SHELL_PNGS.items():
            render_circular_badge(prod, px).save(shell_icons / filename, format="PNG")

    web_logo = repo_root / "apps" / "desktop" / "web" / "static" / "logo.png"
    if web_logo.parent.is_dir():
        render_circular_badge(prod, 512).save(web_logo, format="PNG")


def generate_preview(preview_path: Path, font_paths: Iterable[Path]) -> None:
    width, height = 1080, 620
    img = Image.new("RGBA", (width, height), (22, 18, 16, 255))
    draw = ImageDraw.Draw(img)

    # Top half: dark background (#141110), Bottom half: light background (#F6EFEA)
    draw.rectangle([0, 0, width, height // 2], fill=(20, 17, 16, 255))
    draw.rectangle([0, height // 2, width, height], fill=(246, 239, 234, 255))
    draw.line([0, height // 2, width, height // 2], fill=(120, 105, 96, 120), width=2)

    font_path = next((p for p in font_paths if p.is_file()), None)
    if font_path:
        title_font = ImageFont.truetype(str(font_path), 24)
        sub_font = ImageFont.truetype(str(font_path), 16)
    else:
        title_font = ImageFont.load_default()
        sub_font = ImageFont.load_default()

    ordered = [CHANNELS["release"], CHANNELS["beta"], CHANNELS["nightly"]]
    col_w = width // 3
    icon_px = 160

    for row_idx, (y_base, fg_title, fg_sub) in enumerate(
        [
            (32, (244, 234, 226, 255), (185, 168, 156, 255)),
            (height // 2 + 32, (33, 26, 22, 255), (105, 89, 79, 255)),
        ]
    ):
        for col_idx, brand in enumerate(ordered):
            cx = col_idx * col_w + col_w // 2
            badge = render_circular_badge(brand, icon_px)
            img.alpha_composite(badge, (cx - icon_px // 2, y_base))
            t_box = draw.textbbox((0, 0), brand.label, font=title_font)
            tw = t_box[2] - t_box[0]
            draw.text((cx - tw // 2, y_base + icon_px + 14), brand.label, fill=fg_title, font=title_font)

            sub = f"{brand.subtitle} ({brand.bg_hex} / {brand.bar_hex})"
            s_box = draw.textbbox((0, 0), sub, font=sub_font)
            sw = s_box[2] - s_box[0]
            draw.text((cx - sw // 2, y_base + icon_px + 48), sub, fill=fg_sub, font=sub_font)

    preview_path.parent.mkdir(parents=True, exist_ok=True)
    img.convert("RGB").save(preview_path, format="PNG")


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate Seaow Music channel icons.")
    parser.add_argument("--repo-root", type=Path, default=REPO_ROOT)
    parser.add_argument("--preview", type=Path, default=None)
    args = parser.parse_args()

    generate_channel_assets(args.repo_root)
    if args.preview is not None:
        fonts = [
            args.repo_root / "apps/flutter/assets/fonts/google_sans_semibold.ttf",
            args.repo_root / "apps/flutter/assets/fonts/google_sans_regular.ttf",
            Path("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
        ]
        generate_preview(args.preview, fonts)
        print(f"Preview written to {args.preview}")
    print("Generated release (Espresso Dark), beta (Crema Light), and nightly (Cold Brew Midnight) icons.")


if __name__ == "__main__":
    main()
