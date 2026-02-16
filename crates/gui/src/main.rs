mod telemetry;
mod ui;

fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions::default();
    eframe::run_native("ljudanteckning", native_options, Box::new(|cc| Box::new(ui::App::new(cc))))
}
