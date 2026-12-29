mod accounts;
pub mod android_keystore;
mod anti_capture;
mod commands;
pub mod crypto;
pub mod errors;
mod filebytes;
mod io_json;
pub mod io_xlsx;
pub mod models;
mod settings;
mod site_catalog;
pub mod ssh_key;
pub mod totp;
pub mod vault;

use accounts::RecentStore;
use settings::SettingsState;
use site_catalog::UserCatalogState;
use tauri::Manager;
use vault::VaultState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_window_state::Builder::new().build())
        .setup(|app| {
            let data_dir = app.path().app_data_dir().expect("无法获取应用数据目录");
            let settings_path = data_dir.join("settings.json");
            let recent_path = data_dir.join("recent_files.json");
            let user_catalog_path = data_dir.join("site_catalog_user.json");
            app.manage(VaultState::new());
            app.manage(SettingsState::new(settings_path));
            app.manage(RecentStore::new(recent_path));
            app.manage(UserCatalogState::new(user_catalog_path));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::vault_status,
            commands::create_vault_at,
            commands::unlock_with_path,
            commands::lock_vault,
            commands::list_passwords,
            commands::get_password,
            commands::add_password,
            commands::delete_password,
            commands::update_password,
            commands::get_password_history,
            commands::generate_totp,
            commands::parse_otpauth,
            commands::read_ssh_key_file,
            commands::parse_ssh_key,
            commands::default_ssh_path,
            commands::export_ssh_key,
            commands::read_file_b64,
            commands::write_file_b64,
            commands::default_home_path,
            commands::parse_android_keystore,
            commands::create_android_keystore,
            commands::export_xlsx,
            commands::import_xlsx,
            commands::backup_to_file,
            commands::restore_from_file,
            commands::get_settings,
            commands::update_settings,
            commands::list_roles,
            commands::list_templates,
            commands::upsert_template,
            commands::delete_template,
            commands::seed_default_templates,
            commands::export_templates_json,
            commands::import_templates_json,
            commands::create_local_backup,
            commands::list_local_backups,
            commands::delete_local_backup,
            commands::restore_local_backup,
            commands::cleanup_backups,
            commands::collect_tag_counts,
            commands::rename_tag,
            commands::delete_tag,
            commands::list_tag_registry,
            commands::save_tag_registry,
            commands::upsert_tag_def,
            commands::remove_tag_def,
            commands::merge_tags,
            commands::get_tag_stats,
            commands::get_tag_hierarchy,
            commands::rollback_password,
            commands::list_site_catalog,
            commands::suggest_site,
            commands::export_site_catalog,
            commands::list_catalog_tags,
            commands::import_site_catalog,
            commands::reset_site_catalog,
            commands::has_user_catalog,
            commands::list_preset_personas,
            commands::import_preset_catalog,
            commands::import_preset_persona,
            commands::list_catalog_tag_stats,
            commands::get_user_primary_tags,
            commands::set_user_primary_tags,
            commands::verify_master_password,
            commands::rekey_vault,
            commands::apply_anti_capture,
            commands::export_xlsx_template,
            commands::list_recent,
            commands::upsert_recent,
            commands::remove_recent,
            commands::clear_recent,
            commands::bcrypt_hash,
            commands::bcrypt_verify,
            commands::path_exists,
            commands::legacy_vault_exists,
            commands::cache_favicon,
            commands::check_url_health,
            commands::batch_add_tag,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
