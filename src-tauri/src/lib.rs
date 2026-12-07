mod modules;
mod opened;
mod shared;
#[cfg(test)]
mod testing;

/// Full-screen reading: on Android the status and navigation bars hide (a swipe from the
/// edge shows them for a moment); elsewhere the window goes full screen. Async, so the
/// Android call can wait for the UI thread without holding it.
#[tauri::command]
async fn set_fullscreen<R: tauri::Runtime>(
    _app: tauri::AppHandle<R>,
    _window: tauri::WebviewWindow<R>,
    on: bool,
) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        _app.state::<tauri_plugin_system_bars::SystemBars<R>>()
            .set_immersive(on)
    }
    #[cfg(desktop)]
    {
        _window.set_fullscreen(on).map_err(|e| e.to_string())
    }
    // iOS has no window full screen; the reader still hides its own bars.
    #[cfg(target_os = "ios")]
    {
        let _ = on;
        Ok(())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // Registered first: a second launch hands its sign-in link (to the deep-link plugin)
    // or its book files to the running app, and ends.
    #[cfg(desktop)]
    let builder = {
        builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            use tauri::Manager;
            let files = argv
                .into_iter()
                .skip(1)
                .map(std::path::PathBuf::from)
                .filter(|p| p.is_file())
                .map(|p| p.display().to_string())
                .collect();
            app.state::<opened::OpenedFiles>().push(app, files);
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
    };
    builder
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_folder_picker::init())
        .plugin(tauri_plugin_system_bars::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_background_work::init())
        .manage(bennovel_book_files::OpenBooks::default())
        .manage(opened::OpenedFiles::from_args())
        .setup(|_app| {
            use tauri::Manager;
            // The genre terms the translation uses: built into their own file once
            // per version of the data.
            if let Ok(dir) = _app.path().app_data_dir() {
                modules::genre_terms::init(&dir);
            }
            // AI translation runs in the background, one chapter at a time.
            let learn = modules::wiki::LearnQueue::start(_app.handle().clone());
            _app.manage(bennovel_core::modules::translate::RunBoard::default());
            _app.manage(modules::translate::TranslationQueue::start(
                _app.handle().clone(),
                learn,
            ));
            // Smart merge's AI step, in the background too.
            _app.manage(modules::wiki::MergeQueue::start(_app.handle().clone()));
            // Android: a foreground service with the progress keeps it going with the
            // screen off.
            #[cfg(target_os = "android")]
            modules::translate::background_notice::start(_app.handle().clone());
            // Android: the WebView starts without view focus, so the first tap on a text
            // field only focuses the WebView itself and the keyboard stays hidden. Give it
            // focus up front so that first tap opens the keyboard.
            // Also, after an update the WebView's cache can still hold the previous version's
            // files, and the app then opens on an empty page until the cache is cleared.
            // Clear it once per new version (books and settings are not in that cache).
            #[cfg(target_os = "android")]
            if let Some(window) = _app.get_webview_window("main") {
                let version = _app.package_info().version.to_string();
                let marker = _app
                    .path()
                    .app_data_dir()
                    .ok()
                    .map(|d| d.join("webview-version"));
                let updated = marker.as_ref().map_or(false, |m| {
                    std::fs::read_to_string(m).ok().as_deref() != Some(version.as_str())
                });
                let _ = window.with_webview(move |webview| {
                    use jni::objects::JValue;
                    webview.jni_handle().exec(move |env, _, webview| {
                        if updated {
                            let _ =
                                env.call_method(webview, "clearCache", "(Z)V", &[JValue::Bool(1)]);
                            let _ = env.call_method(webview, "reload", "()V", &[]);
                        }
                        let _ = env.call_method(
                            webview,
                            "setFocusableInTouchMode",
                            "(Z)V",
                            &[JValue::Bool(1)],
                        );
                        let _ = env.call_method(webview, "requestFocus", "()Z", &[]);
                    });
                });
                if let (true, Some(m)) = (updated, marker) {
                    let _ = m.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::write(m, version);
                }
            }
            // Linux (and Windows dev builds) register the bennovel:// sign-in links at run time.
            #[cfg(any(target_os = "linux", all(debug_assertions, windows)))]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                _app.deep_link().register_all()?;
            }
            Ok(())
        })
        .register_asynchronous_uri_scheme_protocol("bookimg", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let path = request.uri().path().to_string();
            // Decoding and drawing pages is slow; keep it off the webview's thread.
            std::thread::spawn(move || {
                let response = if path.starts_with("/cover/") {
                    modules::books::library_commands::serve_cover(&app, &path)
                } else {
                    modules::reader::tauri_commands::serve_image(&app, &path)
                };
                responder.respond(response);
            });
        })
        .invoke_handler(tauri::generate_handler![
            modules::reader::tauri_commands::book_open,
            modules::reader::tauri_commands::book_section,
            modules::reader::tauri_commands::book_close,
            modules::books::tauri_commands::library_list,
            modules::books::library_commands::library_import,
            modules::books::library_commands::library_add_chapter,
            modules::books::library_commands::library_import_folder,
            modules::books::library_commands::library_import_android_folder,
            modules::books::library_commands::library_open,
            modules::ocr::tauri_commands::library_ocr_next,
            modules::ocr::tauri_commands::library_ocr_page,
            modules::ocr::tauri_commands::library_ocr_save,
            modules::books::library_commands::library_detail,
            modules::books::tauri_commands::library_save_progress,
            modules::books::tauri_commands::library_update,
            modules::books::tauri_commands::library_delete,
            modules::replace_rules::tauri_commands::replace_rules_get,
            modules::replace_rules::tauri_commands::replace_rules_set,
            modules::backup::tauri_commands::library_backup,
            modules::backup::tauri_commands::library_restore,
            modules::llm::tauri_commands::llm_config_get,
            modules::llm::tauri_commands::llm_config_set,
            modules::translate::tauri_commands::ai_parallel_get,
            modules::translate::tauri_commands::ai_parallel_set,
            modules::translate::tauri_commands::ai_translate_chapter,
            modules::translate::tauri_commands::ai_marks,
            modules::translate::tauri_commands::ai_chapter,
            modules::translate::tauri_commands::ai_versions,
            modules::translate::tauri_commands::ai_translate_book,
            modules::translate::tauri_commands::ai_progress,
            modules::translate::tauri_commands::ai_live,
            modules::translate::tauri_commands::ai_status,
            modules::translate::tauri_commands::ai_chapter_stop,
            modules::translate::tauri_commands::ai_chapter_remove,
            modules::translate::tauri_commands::ai_clear,
            modules::translate::tauri_commands::ai_chapter_draft,
            modules::translate::tauri_commands::ai_translate_passage,
            modules::translate::tauri_commands::ai_cancel,
            modules::translate::tauri_commands::ai_resume,
            modules::translate::tauri_commands::ai_pause,
            modules::translate::tauri_commands::ai_resume_book,
            modules::wiki::tauri_commands::wiki_get,
            modules::wiki::tauri_commands::wiki_set_auto,
            modules::wiki::tauri_commands::wiki_merge,
            modules::wiki::tauri_commands::wiki_merge_entry,
            modules::wiki::tauri_commands::wiki_merge_entry_allow,
            modules::wiki::tauri_commands::wiki_merge_suggest,
            modules::wiki::tauri_commands::wiki_at,
            modules::wiki::tauri_commands::wiki_merge_ai_start,
            modules::wiki::tauri_commands::wiki_merge_ai_status,
            modules::wiki::tauri_commands::wiki_merge_ai_control,
            modules::wiki::tauri_commands::wiki_merge_entry_ai,
            modules::wiki::tauri_commands::wiki_retranslate_ask,
            modules::wiki::tauri_commands::wiki_entry_passages,
            modules::wiki::tauri_commands::wiki_merge_junk,
            modules::wiki::tauri_commands::wiki_retranslate_apply,
            modules::wiki::tauri_commands::wiki_levels_set,
            modules::wiki::tauri_commands::wiki_levels_ai,
            modules::wiki::tauri_commands::wiki_merge_apply,
            modules::translate::tauri_commands::ai_prefs_get,
            modules::translate::tauri_commands::ai_prefs_set,
            modules::wiki::tauri_commands::wiki_search,
            modules::wiki::tauri_commands::wiki_save,
            modules::global_wiki::tauri_commands::global_wiki_list,
            modules::global_wiki::tauri_commands::global_wiki_save,
            modules::global_wiki::tauri_commands::global_wiki_remove,
            modules::wiki::tauri_commands::wiki_remove,
            modules::wiki::tauri_commands::wiki_unlink,
            modules::wiki::tauri_commands::wiki_unblock,
            modules::wiki::tauri_commands::wiki_remove_many,
            modules::wiki::tauri_commands::wiki_apply_to_text,
            modules::wiki::tauri_commands::wiki_merge_skip,
            modules::wiki::tauri_commands::wiki_relate,
            modules::wiki::tauri_commands::wiki_unrelate,
            modules::wiki::tauri_commands::wiki_missing,
            modules::wiki::tauri_commands::wiki_translate,
            opened::take_opened_files,
            set_fullscreen,
        ])
        .build(tauri::generate_context!())
        .expect("error while building BenNovel")
        .run(|_app, _event| {
            // Android and macOS hand files to open to the running app.
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
            if let tauri::RunEvent::Opened { urls } = _event {
                use tauri::Manager;
                let files = urls
                    .into_iter()
                    .filter(|u| matches!(u.scheme(), "file" | "content"))
                    .map(String::from)
                    .collect();
                _app.state::<opened::OpenedFiles>().push(_app, files);
            }
        });
}
