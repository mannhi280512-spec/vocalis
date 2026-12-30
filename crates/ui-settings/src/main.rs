#![deny(unsafe_op_in_unsafe_fn)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Tiến trình Cài đặt riêng biệt `vocalis-settings.exe` (ADR-03).
//! Khi đóng cửa sổ này, toàn bộ RAM của egui/OpenGL (~40–80 MB) được trả hoàn toàn cho hệ thống.

mod app;
mod downloader;
mod ipc_client;
mod pages;
mod theme;
mod update_checker;

use anyhow::Result;
use clap::Parser;
use eframe::egui;
use tracing_subscriber::EnvFilter;

use crate::app::SettingsApp;
use crate::pages::SettingsPage;

#[derive(Debug, Parser)]
#[command(
    name = "vocalis-settings",
    about = "Cài đặt Vocalis (Offline, Việt–Anh)"
)]
struct Cli {
    /// Trang mở sẵn: general | audio | language | commands | models | accessibility | about
    #[arg(long)]
    page: Option<String>,

    /// Tự động đóng sau N giây (dùng cho smoke test tự động).
    #[arg(long)]
    exit_after: Option<u64>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

    let initial_page = cli
        .page
        .as_deref()
        .and_then(SettingsPage::from_slug)
        .unwrap_or(SettingsPage::General);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Vocalis — Cài đặt")
            .with_inner_size([1020.0, 720.0])
            .with_min_inner_size([780.0, 540.0]),
        renderer: eframe::Renderer::Glow,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "Vocalis — Cài đặt",
        options,
        Box::new(move |cc| Ok(Box::new(SettingsApp::new(cc, initial_page, cli.exit_after)))),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {e}"))?;

    Ok(())
}
