use android_activity::AndroidApp;
use jni::{
    objects::{JObject, JString},
    JNIEnv, JavaVM,
};

type R<T> = jni::errors::Result<T>;

fn with_env<T>(app: &AndroidApp, f: impl FnOnce(&mut JNIEnv, &JObject) -> R<T>) -> Option<T> {
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let act = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let r = f(&mut env, &act);
    if r.is_err() {
        let _ = env.exception_clear();
    }
    r.ok()
}

/// true when the app can access all files (Android 11+: MANAGE_EXTERNAL_STORAGE).
pub fn has_all_files(app: &AndroidApp) -> bool {
    with_env(app, |env, _| {
        let sdk = env
            .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
            .i()?;
        if sdk < 30 {
            return Ok(true);
        }
        env.call_static_method(
            "android/os/Environment",
            "isExternalStorageManager",
            "()Z",
            &[],
        )?
        .z()
    })
    .unwrap_or(false)
}

/// Opens the system settings page where the user grants "All files access".
pub fn request_all_files(app: &AndroidApp) {
    let _ = with_env(app, |env, act| {
        let pkg_obj: JObject = env
            .call_method(act, "getPackageName", "()Ljava/lang/String;", &[])?
            .l()?;
        let pkg: String = env.get_string(&JString::from(pkg_obj))?.into();

        let try_intent = |env: &mut JNIEnv, action: &str, with_uri: bool| -> R<()> {
            let a = env.new_string(action)?;
            let intent = env.new_object(
                "android/content/Intent",
                "(Ljava/lang/String;)V",
                &[(&a).into()],
            )?;
            if with_uri {
                let s = env.new_string(format!("package:{pkg}"))?;
                let uri = env
                    .call_static_method(
                        "android/net/Uri",
                        "parse",
                        "(Ljava/lang/String;)Landroid/net/Uri;",
                        &[(&s).into()],
                    )?
                    .l()?;
                env.call_method(
                    &intent,
                    "setData",
                    "(Landroid/net/Uri;)Landroid/content/Intent;",
                    &[(&uri).into()],
                )?;
            }
            env.call_method(
                act,
                "startActivity",
                "(Landroid/content/Intent;)V",
                &[(&intent).into()],
            )?;
            Ok(())
        };

        if try_intent(
            env,
            "android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION",
            true,
        )
        .is_err()
        {
            let _ = env.exception_clear();
            try_intent(env, "android.settings.MANAGE_ALL_FILES_ACCESS_PERMISSION", false)?;
        }
        Ok(())
    });
}
