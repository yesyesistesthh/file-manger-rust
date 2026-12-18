mod app;
mod arabic;
mod edit;
mod fsops;
mod highlight;
mod perm;

use android_activity::AndroidApp;

#[no_mangle]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );

    let options = eframe::NativeOptions {
        android_app: Some(app.clone()),
        ..Default::default()
    };

    let _ = eframe::run_native(
        "Fast Files",
        options,
        Box::new(move |cc| Ok(Box::new(app::FmApp::new(cc, app.clone())))),
    );
}
