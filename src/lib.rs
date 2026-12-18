mod app;
mod arabic;
mod edit;
mod fsops;
mod highlight;
mod perm;

use android_activity::AndroidApp;
use winit::platform::android::EventLoopBuilderExtAndroid;

#[no_mangle]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );
    let app_for_loop = app.clone();
    let options = eframe::NativeOptions {
        event_loop_builder: Some(Box::new(move |builder| {
            builder.with_android_app(app_for_loop);
        })),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Fast Files",
        options,
        Box::new(move |cc| Ok(Box::new(app::FmApp::new(cc, app.clone())))),
    );
}
