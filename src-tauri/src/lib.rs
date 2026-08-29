mod artifacts;
mod db;
mod imports;
mod mcp;
mod scan;
mod settings;
mod skills;
mod tools;

use db::SqliteDbState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }

            let app_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| e.to_string())
                .unwrap_or_else(|_| std::path::PathBuf::from("."));

            let db_state = SqliteDbState::new(&app_dir)?;
            app.manage(db_state);
            app.manage(scan::ScanControl::default());
            app.manage(skills::workspace_scanner::SkillWorkspaceSnapshotRegistry::default());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            artifacts::commands::get_artifact_preferences,
            artifacts::commands::save_artifact_preferences,
            artifacts::commands::get_artifacts,
            artifacts::commands::scan_artifacts,
            artifacts::commands::adopt_artifact_candidates,
            artifacts::commands::remove_artifact,
            artifacts::commands::refresh_artifact_health,
            artifacts::commands::reveal_artifact,
            artifacts::commands::open_artifact,
            artifacts::commands::list_artifact_projects,
            artifacts::commands::create_artifact_project,
            artifacts::commands::update_artifact_project,
            artifacts::commands::delete_artifact_project,
            artifacts::commands::assign_artifact_root_project,
            artifacts::commands::update_artifact_metadata,
            artifacts::commands::scan_artifacts_incremental,
            artifacts::commands::adopt_artifact_changes,
            artifacts::commands::get_artifact_preview,
            settings::commands::get_settings,
            settings::commands::save_settings,
            scan::cancel_scan,
            tools::commands::get_tool_list,
            tools::commands::get_tool_detail,
            tools::commands::add_custom_tool,
            tools::commands::update_tool,
            tools::commands::delete_tool,
            tools::commands::get_tool_groups,
            tools::commands::add_tool_group,
            tools::commands::delete_tool_group,
            tools::commands::get_tool_preferences,
            tools::commands::save_tool_preferences,
            tools::commands::install_tool,
            tools::commands::uninstall_tool,
            tools::commands::launch_tool,
            tools::commands::detect_tools,
            tools::commands::mark_as_installed,
            tools::commands::preview_tool_import,
            tools::commands::import_tool_preset,
            tools::commands::adopt_discovered_tools,
            tools::commands::export_tool_preset,
            tools::commands::get_preset_tools,
            tools::commands::scan_agents,
            tools::commands::scan_agent_presets,
            tools::commands::list_executables,
            tools::commands::check_path_exists,
            tools::commands::find_icons_in_dir,
            tools::commands::read_file_as_data_url,
            tools::commands::extract_exe_icon_as_data_url,
            tools::commands::delete_all_tools,
            skills::commands::get_skill_list,
            skills::commands::get_skill_detail,
            skills::commands::read_skill_file,
            skills::commands::write_skill_file,
            skills::commands::add_skill,
            skills::commands::update_skill,
            skills::commands::delete_skill,
            skills::commands::delete_skills,
            skills::commands::sync_skill,
            skills::commands::preview_skill_import,
            skills::commands::import_skills,
            skills::commands::export_skills,
            skills::commands::list_skill_package_files,
            skills::commands::read_skill_package_file,
            skills::commands::write_skill_package_file,
            skills::commands::scan_skill_inventory,
            skills::commands::adopt_scanned_skills,
            skills::commands::get_skill_scan_roots,
            skills::commands::save_skill_scan_roots,
            skills::commands::inspect_skill_path,
            skills::commands::open_scanned_skill_location,
            skills::commands::get_skill_target_roots,
            skills::commands::check_skill_health,
            skills::workspace_commands::get_skill_workspace_preferences,
            skills::workspace_commands::save_skill_workspace_sources,
            skills::workspace_commands::save_skill_workspace_adapters,
            skills::workspace_commands::save_skill_workspace_configuration,
            skills::workspace_commands::save_skill_workspace_ui_state,
            skills::workspace_commands::scan_skill_workspaces,
            skills::workspace_commands::read_scanned_skill_content,
            skills::workspace_commands::list_scanned_skill_package_files,
            skills::workspace_commands::read_scanned_skill_package_file,
            skills::workspace_commands::reveal_scanned_skill,
            skills::workspace_commands::open_scanned_skill_file,
            skills::workspace_commands::open_scanned_workspace_directory,
            skills::workspace_commands::open_scanned_tool_root,
            mcp::commands::get_mcp_list,
            mcp::commands::get_mcp_detail,
            mcp::commands::add_mcp,
            mcp::commands::update_mcp,
            mcp::commands::delete_mcp,
            mcp::commands::test_mcp_connection,
            mcp::commands::preview_mcp_client_deployment,
            mcp::commands::deploy_mcp_to_client,
            mcp::commands::preview_mcp_import,
            mcp::commands::import_mcps,
            mcp::commands::export_mcps,
            mcp::commands::scan_mcp_inventory,
            mcp::commands::adopt_scanned_mcps,
            mcp::commands::get_mcp_scan_roots,
            mcp::commands::save_mcp_scan_roots,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
